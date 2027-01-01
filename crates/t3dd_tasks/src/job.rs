//! The background jobs (§3.13): the jobs of the commands, which
//! `Registry::step_job` moves forward, and the jobs in steps of the engine (`SteppedJob`). Each
//! lives in a place of a fixed reserve made at start, and each step is a token — never a task
//! of the reserve of tasks: nothing allocates per step, per wake or per resume, nothing takes a
//! lock. A job of a command never runs on a frame worker; a step of a job of the engine goes to
//! the shelf of steps, taken by the frame workers between two runs and by the service family
//! at any time. A token a full shelf refuses waits in the list of resumes of that shelf, taken
//! back by the next take there. Only the jobs of priority `Background` give way to energy.
//!
//! A step of a job a person waits for — a job of a command declared `interactive`, a job in
//! steps of the engine of priority `Interactive` — goes to the shelf of the waited steps while a
//! waited worker lives: the waited worker counts the time the job spends
//! on it, and past `task.waited_job_budget_ms` its next steps go back to the service, as before
//! the amendment, until its end.

use core::any::Any;
use core::num::NonZeroUsize;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::{CacheAligned, TaskScratch};
use t3dd_base::{ErrorCode, HasErrorCode, NanoDuration, Nanos};
use t3dd_collections::BoundedQueue;
use t3dd_command::{
    BackgroundRunner, CommandError, JobId, JobPoll, JobPriority, JobStep, JobTask, Registry,
    SpawnRefused,
};
use t3dd_topology::{EnergyState, ThermalLevel};

use crate::atomics::{AtomicWord, Atomics, CountingWord, Hardware, generation_of, phase_of, word};
use crate::commands::{JOB_SLOTS_MOST, MOST_PARTICIPANT_PLACES, TaskSettings};
use crate::participant::{
    Count, Family, NodeRank, Occupant, ReserveRule, Shared, TaskContext, TaskError, copy_cell,
    notify_shelf, put_cell, waited_posted, waited_shelf,
};
use crate::queue::{Band, Shelf, TOKEN_GENERATION_MASK, TaskRef, Token};

// The largest table of the jobs the settings admit — the most places of the commands
// (`job.max_running`), one more per place of participant, the most places of the jobs in
// steps — holds in the place of a token: a step never names another place.
const _: () = {
    let most_commands = t3dd_command::settings::bounds::JOB_MAX_RUNNING_MOST;
    assert!(
        most_commands as u64 + MOST_PARTICIPANT_PLACES + JOB_SLOTS_MOST as u64
            <= crate::queue::TOKEN_PLACE_MASK + 1
    );
};

/// The settings of the jobs (§9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct JobConfig {
    /// `task.job_slots`: the places of the jobs in steps of the engine.
    pub job_slots: Count,
    /// `task.job_slots.*`: the rule of `Auto`.
    pub job_slots_rule: ReserveRule,
    /// The places of the jobs of the commands: `job.max_running` of `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, which the
    /// facade passes — not a setting of this crate.
    pub command_places: u32,
    /// `task.step_overruns_before_demotion`.
    pub step_overruns_before_demotion: u32,
    /// `task.background.respect_energy`.
    pub respect_energy: bool,
    /// `task.background.pause_at_thermal`.
    pub pause_at_thermal: ThermalLevel,
}

/// A job in steps of the engine (§3.13): each call does a piece and answers `Continue` or
/// `Done`; it resumes from a cursor in its own data, owns what it reads and writes, never
/// waits, reads `TaskContext::should_yield` often and `is_cancelled` between two steps — but a
/// job declared indivisible (`JobTraits::indivisible`), which does its whole work in one step. A step
/// that panics ends its job in fault: the panic is written to the journal, the job is dropped,
/// its handle reads `SteppedJobState::Failed` — cancelled or not —, and the thread that played
/// the step goes on.
pub trait SteppedJob: Send + 'static {
    /// One step.
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep;

    /// Its name, which a step that overruns its budget is counted under.
    fn name(&self) -> &'static str {
        core::any::type_name::<Self>()
    }
}

/// What a job in steps declares of itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct JobTraits {
    /// Its priority: `Background` gives way to energy; `Interactive`, a person waits for its
    /// end (a module switched on): played by the waited workers while one lives, at
    /// `task.waited_class`, within `task.waited_job_budget_ms`.
    pub priority: JobPriority,
    /// It blocks in the system: taken by the service family only, at most
    /// `task.service.max_blocking` at once.
    pub blocking: bool,
    /// Its step does not give way (it never reads `should_yield`): a calculation of one piece,
    /// such as a library that cannot be cut. Its steps go to the shelf of the indivisible steps
    /// of the band `Deferred`, which the workers of service take — never to the shelf of steps
    /// nor to a frame worker; without a worker of service, an attached participant takes it only
    /// while no run of a frame band is open, and a thread that waits on the service likewise.
    /// `Interactive`, it goes to the waited workers first while one lives, as any job a person
    /// waits for — and waited workers live only beside workers of service —, to the shelf of the
    /// indivisible steps otherwise. Its step is not counted against the budget of a step
    /// (`task.step_overran`), which guards the frame workers only (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
    /// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    pub indivisible: bool,
    /// It prepares what an image will need — a creation of a pipeline — (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`):
    /// with `indivisible` and without `blocking`, its steps go to the shelf of
    /// preparation, which the helpers of preparation take besides the takers of the indivisible
    /// steps while a window of preparation is open, every taker within the bound of memory; a
    /// step a person waits for (`Interactive`) goes to the waited workers first outside a window,
    /// as before. Without `indivisible`, or with `blocking`, the marker changes nothing.
    pub preparation: bool,
}

/// A job in steps, posted: its place and generation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct JobHandle {
    place: u32,
    generation: u64,
}

/// What a job in steps is now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SteppedJobState {
    /// Its token is posted, or kept in a list of resumes: it waits for its next step, between
    /// two steps included.
    Queued {
        /// Its progress, in thousandths.
        permille: u32,
        /// The stage it published last, if any.
        stage: Option<&'static str>,
    },
    /// Its step runs.
    Running {
        /// Its progress, in thousandths.
        permille: u32,
        /// The stage it published last, if any.
        stage: Option<&'static str>,
    },
    /// Paused for energy (a job of priority `Background`): posted again when the pause lifts,
    /// or when it is cancelled.
    Paused {
        /// Its progress, in thousandths.
        permille: u32,
        /// The stage it published last, if any.
        stage: Option<&'static str>,
    },
    /// It ended. A handle whose place has ended another job since reads `Finished`.
    Finished,
    /// It was cancelled before it ended.
    Cancelled,
    /// A step panicked: the job ended in fault, even when it was cancelled.
    Failed {
        /// Why: `task.job_panicked`.
        code: ErrorCode,
    },
}

/// How a job ended, as the word of the end of its place keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ending {
    /// It ended by itself, or its place was found empty.
    Finished,
    /// It was cancelled.
    Cancelled,
    /// A step panicked: this wins over a cancel.
    Failed,
}

/// Fixed (structure): the bits of the outcome, under the generation in the word of the end of
/// a place.
const ENDING_BITS: u32 = 2;
/// Fixed (structure): the mask of the outcome in the word of the end.
const ENDING_MASK: u64 = (1 << ENDING_BITS) - 1;
/// Fixed (structure): the outcome `Finished`.
const ENDED_FINISHED: u64 = 0;
/// Fixed (structure): the outcome `Cancelled`.
const ENDED_CANCELLED: u64 = 1;
/// Fixed (structure): the outcome `Failed`.
const ENDED_FAILED: u64 = 2;

// A generation holds in the bits a word leaves above its phase: shifted above the outcome
// instead, it still holds in the word of the end.
const _: () = assert!(ENDING_BITS <= crate::atomics::PHASE_BITS);

impl Ending {
    /// Its bits in the word of the end: a `match` without a joker.
    const fn bits(self) -> u64 {
        match self {
            Self::Finished => ENDED_FINISHED,
            Self::Cancelled => ENDED_CANCELLED,
            Self::Failed => ENDED_FAILED,
        }
    }

    /// The outcome of a cancel read at the end.
    const fn of_cancel(cancelled: bool) -> Self {
        if cancelled {
            Self::Cancelled
        } else {
            Self::Finished
        }
    }
}

/// What the jobs did, for `task.status`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct JobStatus {
    /// The places of the jobs of the commands: `job.max_running`, plus one per participant
    /// that may play a step at once.
    pub command_places: u32,
    /// The places of the jobs in steps.
    pub stepped_places: u32,
    /// The places that hold a job now.
    pub in_use: u32,
    /// The jobs paused for energy now.
    pub paused: u32,
    /// Whether the jobs of priority `Background` are paused for energy.
    pub background_paused: bool,
    /// The pause is asked by the low power mode of the system.
    pub paused_for_low_power: bool,
    /// The pause is asked by the thermal state, at or past `task.background.pause_at_thermal`.
    pub paused_for_heat: bool,
    /// The tokens a full shelf refused, kept in its list of resumes (`task.overflowed`).
    pub overflowed: u64,
    /// The jobs of the commands dropped because their registry was gone.
    pub registry_gone: u64,
    /// The steps longer than their budget (`task.step_overran`).
    pub step_overruns: u64,
    /// The jobs in steps sent to the service family for their overruns.
    pub demotions: u64,
    /// The name of the last job whose step overran.
    pub last_overran: Option<&'static str>,
    /// The steps, and the tasks posted `TaskTraits::waited`, the waited workers played.
    pub waited_tasks_run: u64,
    /// The longest time between the post of a waited step of a job and its start, in
    /// nanoseconds; the tasks posted `TaskTraits::waited` are not in it.
    pub waited_start_delay_ns_max: u64,
    /// The jobs sent back to the service past `task.waited_job_budget_ms`.
    pub waited_jobs_demoted: u64,
}

/// Fixed (structure): a place free, the state a place starts in.
const FREE: u64 = 0;
/// Fixed (structure): a place whose token is posted, or kept in a list of resumes.
const QUEUED: u64 = 1;
/// Fixed (structure): a place whose step runs.
const RUNNING: u64 = 2;
/// Fixed (structure): a place paused for energy, in the list of the pauses.
const PAUSED: u64 = 3;

/// Fixed (structure): the stored value of the priority `Interactive`.
const INTERACTIVE_CODE: u8 = 0;
/// Fixed (structure): the stored value of the priority `Normal`.
const NORMAL_CODE: u8 = 1;
/// Fixed (structure): the stored value of the priority `Background`.
const BACKGROUND_CODE: u8 = 2;

/// The stored value of `priority`: a `match` without a joker, so that a priority added to
/// the command fails to build here.
const fn priority_code(priority: JobPriority) -> u8 {
    match priority {
        JobPriority::Interactive => INTERACTIVE_CODE,
        JobPriority::Normal => NORMAL_CODE,
        JobPriority::Background => BACKGROUND_CODE,
    }
}

/// The priority of a stored value; `Normal` for a value that is none.
const fn priority_of(code: u8) -> JobPriority {
    match code {
        INTERACTIVE_CODE => JobPriority::Interactive,
        BACKGROUND_CODE => JobPriority::Background,
        _ => JobPriority::Normal,
    }
}

/// Fixed (structure): every thermal level, from the coolest.
const THERMAL_LEVELS: [ThermalLevel; 4] = [
    ThermalLevel::Cool,
    ThermalLevel::Warm,
    ThermalLevel::Hot,
    ThermalLevel::Overheat,
];

/// The thermal level of a stored value, by `thermal_code` itself, the one place of the
/// mapping; `None` for an absent fact.
fn thermal_of(code: u8) -> Option<ThermalLevel> {
    THERMAL_LEVELS
        .into_iter()
        .find(|level| thermal_code(Some(*level)) == code)
}

/// The state of energy last given (`Scheduler::set_energy_state`), for `task.topology.get`:
/// the low power mode and the thermal level, each `None` while absent or never given.
pub(crate) fn energy_reading(shared: &Shared) -> (Option<bool>, Option<ThermalLevel>) {
    let table = &shared.jobs;
    let low_power = match table.low_power.load(Ordering::Relaxed) {
        LOW_POWER_ON => Some(true),
        LOW_POWER_OFF => Some(false),
        _ => None,
    };
    (low_power, thermal_of(table.thermal.load(Ordering::Relaxed)))
}

/// Fixed (structure): the stored value of an absent thermal fact, below every level.
const THERMAL_ABSENT: u8 = 0;
/// Fixed (structure): the stored value of the level `cool`.
const THERMAL_COOL: u8 = 1;
/// Fixed (structure): the stored value of the level `warm`.
const THERMAL_WARM: u8 = 2;
/// Fixed (structure): the stored value of the level `hot`.
const THERMAL_HOT: u8 = 3;
/// Fixed (structure): the stored value of the level `overheat`.
const THERMAL_OVERHEAT: u8 = 4;

/// The stored value of a thermal level: 0 for an absent fact, then one per level in their
/// order, so that two stored values compare as their levels do. A `match` without a joker:
/// a level added to the scale fails to build here.
const fn thermal_code(level: Option<ThermalLevel>) -> u8 {
    match level {
        None => THERMAL_ABSENT,
        Some(ThermalLevel::Cool) => THERMAL_COOL,
        Some(ThermalLevel::Warm) => THERMAL_WARM,
        Some(ThermalLevel::Hot) => THERMAL_HOT,
        Some(ThermalLevel::Overheat) => THERMAL_OVERHEAT,
    }
}

/// A job, as its place holds it between two steps.
enum Work {
    /// A job of a command, with the registry that moves it forward.
    Command {
        task: JobTask,
        registry: Weak<Registry>,
    },
    /// A job in steps of the engine.
    Stepped(Box<dyn SteppedJob>),
}

/// One place of a reserve of jobs, on its own line of cache: two jobs played at once never
/// write the same line.
struct JobPlace {
    /// Its generation and its phase.
    word: AtomicU64,
    /// The job between two steps, in a queue of one place made at start: only the holder of
    /// its token touches it. A queue rather than a cell: a job in steps is `Send`, not `Sync`.
    work: BoundedQueue<Work>,
    /// The generation cancelled, 0 for none: a cancel reaches that job only, never one that
    /// took the place again since.
    cancel: AtomicU64,
    /// The job of a command it holds, by `RawHandle::to_word`; 0 for none.
    command_job: AtomicU64,
    /// The place is in the list of the pauses: inscribed once at
    /// most, so that the list never outgrows the places.
    listed: AtomicBool,
    /// Its first step began.
    started: AtomicBool,
    /// Its progress, in thousandths.
    permille: AtomicU32,
    /// The stage it published last.
    stage: AtomicRefCell<Option<&'static str>>,
    /// Its overruns in a row.
    overruns: AtomicU32,
    /// Sent to the service family until its end: a job in steps for its overruns, a job a person
    /// waits for past `task.waited_job_budget_ms` on the waited workers.
    demoted: AtomicBool,
    /// Sent back to the service past `task.waited_job_budget_ms`: counted once, whether its
    /// overruns sent it there too or not.
    sent_back: AtomicBool,
    /// The time the steps of its job spent on the waited workers, in nanoseconds.
    waited_spent_ns: AtomicU64,
    /// When its token was last posted on the shelf of the waited steps, in nanoseconds of the
    /// clock of the scheduler; 0 when it was not, or its step began since.
    waited_posted_at: AtomicU64,
    /// Its priority, by `priority_code`.
    priority: AtomicU8,
    /// It blocks in the system (read at its spawn).
    blocking: AtomicBool,
    /// Its step does not give way (read at its spawn): the band `Deferred`, never a frame
    /// worker, never counted against the budget of a step.
    indivisible: AtomicBool,
    /// Its steps are steps of preparation (read at its spawn): indivisible, not blocking, marked.
    preparation: AtomicBool,
    /// The last job that ended here: its generation, shifted, and how it ended (`Ending`).
    ended: AtomicU64,
}

impl JobPlace {
    fn new() -> Self {
        Self {
            word: AtomicU64::new(word(1, FREE)),
            work: BoundedQueue::new(NonZeroUsize::MIN),
            cancel: AtomicU64::new(0),
            command_job: AtomicU64::new(0),
            listed: AtomicBool::new(false),
            started: AtomicBool::new(false),
            permille: AtomicU32::new(0),
            stage: AtomicRefCell::new(None),
            overruns: AtomicU32::new(0),
            demoted: AtomicBool::new(false),
            sent_back: AtomicBool::new(false),
            waited_spent_ns: AtomicU64::new(0),
            waited_posted_at: AtomicU64::new(0),
            priority: AtomicU8::new(priority_code(JobPriority::Normal)),
            blocking: AtomicBool::new(false),
            indivisible: AtomicBool::new(false),
            preparation: AtomicBool::new(false),
            ended: AtomicU64::new(0),
        }
    }
}

/// Fixed (structure): the place of the list of resumes of the band `Service`.
const SERVICE_RESUMES: usize = 0;
/// Fixed (structure): the place of the list of resumes of the band `Deferred`.
const DEFERRED_RESUMES: usize = 1;
/// Fixed (structure): the place of the list of resumes of the shelf of steps.
const STEP_RESUMES: usize = 2;
/// Fixed (structure): the place of the list of resumes of the blocking tasks of service.
const BLOCKING_RESUMES: usize = 3;
/// Fixed (structure): the place of the list of resumes of the deferred blocking tasks.
const DEFERRED_BLOCKING_RESUMES: usize = 4;
/// Fixed (structure): the place of the list of resumes of the shelf of the blocking waited
/// steps.
const WAITED_RESUMES: usize = 5;
/// Fixed (structure): the place of the list of resumes of the shelf of the waited steps that do
/// not block.
const WAITED_UNCAPPED_RESUMES: usize = 6;
/// Fixed (structure): the place of the list of resumes of the shelf of the indivisible steps.
const INDIVISIBLE_RESUMES: usize = 7;
/// Fixed (structure): the place of the list of resumes of the shelf of the steps of preparation.
const PREPARATION_RESUMES: usize = 8;
/// Fixed (structure): the place of the list of resumes of the shelf of the steps of preparation a
/// person waits for.
const PREPARATION_WAITED_RESUMES: usize = 9;

/// Fixed (structure): the places of the lists of resumes, one per background shelf that has
/// one: the bands `Service` and `Deferred`,
/// the shelf of steps, the two shelves of blocking tasks, the two shelves of the waited steps,
/// the shelf of the indivisible steps, the shelf of the steps of preparation.
const RESUME_PLACES: [usize; 10] = [
    SERVICE_RESUMES,
    DEFERRED_RESUMES,
    STEP_RESUMES,
    BLOCKING_RESUMES,
    DEFERRED_BLOCKING_RESUMES,
    WAITED_RESUMES,
    WAITED_UNCAPPED_RESUMES,
    INDIVISIBLE_RESUMES,
    PREPARATION_RESUMES,
    PREPARATION_WAITED_RESUMES,
];

/// Fixed (structure): the tokens of the retirement of the bodies replaced a list of resumes
/// holds at most: one, the flag of the retirement being lowered once per task.
const RETIREMENT_TOKENS: usize = 1;

/// The background shelves that have a list of resumes: one per place, each place below
/// their count and no two shelves on one place (checked when this compiles).
const RESUMED_SHELVES: usize = {
    let count = RESUME_PLACES.len();
    let mut at = 0;
    while at < count {
        assert!(RESUME_PLACES[at] < count);
        let mut other = at + 1;
        while other < count {
            assert!(RESUME_PLACES[at] != RESUME_PLACES[other]);
            other += 1;
        }
        at += 1;
    }
    count
};

/// The place of the list of resumes of `shelf`, for a background shelf: a shelf of a frame
/// has none, and costs one comparison here.
#[inline]
fn resume_index(shelf: Shelf) -> Option<usize> {
    match shelf {
        Shelf::Band(Band::Urgent | Band::Frame) => None,
        Shelf::Band(Band::Service) => Some(SERVICE_RESUMES),
        Shelf::Band(Band::Deferred) => Some(DEFERRED_RESUMES),
        Shelf::DeferredForFrame => Some(STEP_RESUMES),
        Shelf::Blocking(Band::Deferred) => Some(DEFERRED_BLOCKING_RESUMES),
        Shelf::Blocking(_) => Some(BLOCKING_RESUMES),
        Shelf::Waited => Some(WAITED_RESUMES),
        Shelf::WaitedUncapped => Some(WAITED_UNCAPPED_RESUMES),
        Shelf::Indivisible => Some(INDIVISIBLE_RESUMES),
        Shelf::Preparation => Some(PREPARATION_RESUMES),
        Shelf::PreparationWaited => Some(PREPARATION_WAITED_RESUMES),
    }
}

/// A shelf and its list of resumes, as the protocol of the resumes moves them: the engine's
/// over the global shelves, the model checker's over its counters.
pub(crate) trait OverflowShelf {
    /// Posts `token` on the shelf; full, it comes back.
    fn push_shelf(&self, token: u64) -> Result<(), u64>;
    /// Takes the oldest token of the shelf.
    fn pop_shelf(&self) -> Option<u64>;
    /// Keeps `token` in the list: never full, a place, a lane or the retirement being there
    /// once at most.
    fn push_list(&self, token: u64);
    /// Takes the oldest token of the list.
    fn pop_list(&self) -> Option<u64>;
}

/// The counts of the protocol of the resumes of one shelf.
pub(crate) struct ResumeCounts<A: Atomics> {
    /// The tokens kept in the list.
    pub(crate) pending: A::U32,
    /// The takes on the shelf: a refill that found the shelf full tries again when one came
    /// meanwhile.
    pub(crate) takes: A::U32,
}

impl<A: Atomics> ResumeCounts<A> {
    pub(crate) fn new() -> Self {
        Self {
            pending: A::U32::new(0),
            takes: A::U32::new(0),
        }
    }
}

/// A token the shelf refused: kept in the list, counted in `pending`,
/// then — after a barrier — moved back if a take made room meanwhile. Facing a take — its pop,
/// a barrier, then the look at `pending` — one of the two always sees the other: a token is
/// never left in a list over an empty shelf. Whether a token went on the shelf.
pub(crate) fn overflow<A: Atomics>(
    counts: &ResumeCounts<A>,
    shelf: &impl OverflowShelf,
    token: u64,
) -> bool {
    shelf.push_list(token);
    counts.pending.fetch_add(1, Ordering::SeqCst);
    A::fence(Ordering::SeqCst);
    refill(counts, shelf)
}

/// Moves one token of the list onto the shelf, when one waits and the shelf has room: one
/// look at `pending` when the list is empty. A token taken out while the shelf was still full
/// goes back to the list, and — after a barrier — is tried again when a take came meanwhile:
/// that take may have looked at the list while this one held its token. Whether one moved.
pub(crate) fn refill<A: Atomics>(counts: &ResumeCounts<A>, shelf: &impl OverflowShelf) -> bool {
    loop {
        if counts.pending.load(Ordering::SeqCst) == 0 {
            return false;
        }
        let seen = counts.takes.load(Ordering::SeqCst);
        let Some(token) = shelf.pop_list() else {
            return false;
        };
        match shelf.push_shelf(token) {
            Ok(()) => {
                counts.pending.fetch_sub(1, Ordering::SeqCst);
                return true;
            }
            Err(token) => {
                shelf.push_list(token);
                A::fence(Ordering::SeqCst);
                if counts.takes.load(Ordering::SeqCst) == seen {
                    // Still full, no take since: the take that comes next makes room.
                    return false;
                }
            }
        }
    }
}

/// A take on a shelf that has a list of resumes. An empty take made room for nobody: it ends
/// on the pop, without a barrier; a token refused meanwhile is moved
/// back by its own overflow, or by the take that empties the shelf after. A take that found
/// a token: a barrier, then the look at `pending`; only when a token waits is the take
/// counted — no shared write in the common case —, a barrier, and one token of the list moved
/// back onto the room it made. The second barrier faces the one of a refill that put a token
/// back: either it sees the take counted and tries again, or this refill sees the token back.
pub(crate) fn take_resumed<A: Atomics>(
    counts: &ResumeCounts<A>,
    shelf: &impl OverflowShelf,
) -> Option<u64> {
    let taken = shelf.pop_shelf()?;
    A::fence(Ordering::SeqCst);
    if counts.pending.load(Ordering::SeqCst) == 0 {
        return Some(taken);
    }
    counts.takes.fetch_add(1, Ordering::SeqCst);
    A::fence(Ordering::SeqCst);
    refill(counts, shelf);
    Some(taken)
}

/// Whether the job of `generation` is the one `cancel` names.
#[inline]
fn cancelled<A: Atomics>(cancel: &A::U64, generation: u64) -> bool {
    cancel.load(Ordering::Relaxed) == generation
}

/// What a cancel found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cancelled {
    /// The job of that generation was gone.
    Gone,
    /// The job is told: it reads so between two steps.
    Told,
    /// The job was paused for energy: queued again, its token to post by the caller.
    Resumed,
}

/// Cancels the job of `generation` in the place whose words are `word_of` and `cancel`: the
/// generation written — never a flag a later job of the place would read —, a barrier, then a
/// job paused for energy queued again, so that its next step sees the cancel. Facing a step
/// that pauses (`pause_unless_cancelled`: the phase written, a barrier, the cancel read), one
/// of the two sees the other; when both do, one exchange wins and one token is posted.
pub(crate) fn cancel_place<A: Atomics>(
    word_of: &A::U64,
    cancel: &A::U64,
    generation: u64,
) -> Cancelled {
    let mut now = word_of.load(Ordering::Acquire);
    if generation_of(now) != generation || phase_of(now) == FREE {
        return Cancelled::Gone;
    }
    // By a maximum: a cancel that comes late never hides that of a later job of the place.
    cancel.fetch_max(generation, Ordering::SeqCst);
    A::fence(Ordering::SeqCst);
    now = word_of.load(Ordering::SeqCst);
    loop {
        if generation_of(now) != generation || phase_of(now) != PAUSED {
            return Cancelled::Told;
        }
        match word_of.compare_exchange(
            now,
            word(generation, QUEUED),
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return Cancelled::Resumed,
            Err(seen) => now = seen,
        }
    }
}

/// What a step that pauses for energy did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Paused {
    /// Paused: posted again when the pause lifts.
    Stays,
    /// Cancelled meanwhile: queued again here, its token to post by the caller.
    Resumed,
    /// Cancelled meanwhile: the cancel queued it again and posts it.
    TakenByCancel,
}

/// The step of the job of `generation` pauses for energy: the phase written, a barrier, then
/// the cancel read again; cancelled meanwhile, the job is queued again
/// by whoever of this and the cancel wins the exchange.
pub(crate) fn pause_unless_cancelled<A: Atomics>(
    word_of: &A::U64,
    cancel: &A::U64,
    generation: u64,
) -> Paused {
    let paused = word(generation, PAUSED);
    word_of.store(paused, Ordering::SeqCst);
    A::fence(Ordering::SeqCst);
    if cancel.load(Ordering::SeqCst) != generation {
        return Paused::Stays;
    }
    match word_of.compare_exchange(
        paused,
        word(generation, QUEUED),
        Ordering::AcqRel,
        Ordering::Acquire,
    ) {
        Ok(_) => Paused::Resumed,
        Err(_) => Paused::TakenByCancel,
    }
}

/// A place paused for energy: inscribed, a barrier, then the flag
/// read again; lowered meanwhile, the list is emptied here. Facing the lift — the flag
/// lowered, a barrier, the list emptied — no place is ever left in the list.
pub(crate) fn pause_place<A: Atomics>(
    paused: &A::Bool,
    inscribe: impl FnOnce(),
    resume: impl FnOnce(),
) {
    inscribe();
    A::fence(Ordering::SeqCst);
    if !paused.load(Ordering::SeqCst) {
        resume();
    }
}

/// The pause lifted: the flag lowered, a barrier, then every place of the list resumed.
pub(crate) fn lift_pause<A: Atomics>(paused: &A::Bool, resume: impl FnOnce()) {
    paused.store(false, Ordering::SeqCst);
    A::fence(Ordering::SeqCst);
    resume();
}

/// One background shelf of the engine and its list.
struct EngineShelf<'a> {
    shared: &'a Shared,
    shelf: Shelf,
    list: &'a BoundedQueue<u64>,
}

impl OverflowShelf for EngineShelf<'_> {
    fn push_shelf(&self, token: u64) -> Result<(), u64> {
        self.shared
            .globals
            .push(self.shelf, TaskRef::from_bits(token))
            .map_err(TaskRef::to_bits)
    }

    fn pop_shelf(&self) -> Option<u64> {
        self.shared.globals.pop(self.shelf).map(TaskRef::to_bits)
    }

    fn push_list(&self, token: u64) {
        let kept = self.list.push(token).is_ok();
        debug_assert!(
            kept,
            "a list of resumes holds a place per job and lane, and one for the retirement"
        );
    }

    fn pop_list(&self) -> Option<u64> {
        self.list.pop()
    }
}

/// The lists of resumes of the background shelves.
pub(crate) struct Resumes {
    lists: [BoundedQueue<u64>; RESUMED_SHELVES],
    counts: [CacheAligned<ResumeCounts<Hardware>>; RESUMED_SHELVES],
}

impl Resumes {
    fn new(capacity: usize) -> Self {
        let capacity = NonZeroUsize::new(capacity).unwrap_or(NonZeroUsize::MIN);
        Self {
            lists: core::array::from_fn(|_| BoundedQueue::new(capacity)),
            counts: core::array::from_fn(|_| CacheAligned(ResumeCounts::new())),
        }
    }
}

/// The reserves of the jobs, the pause for energy and the lists of resumes.
pub(crate) struct JobTable {
    /// The places of the jobs of the commands, then those of the jobs in steps.
    places: Box<[CacheAligned<JobPlace>]>,
    /// The places of the jobs of the commands.
    command_places: u32,
    free_command: BoundedQueue<u32>,
    free_stepped: BoundedQueue<u32>,
    /// The places paused for energy.
    paused: BoundedQueue<u32>,
    /// Whether the jobs of priority `Background` are paused.
    pause: AtomicBool,
    /// The places paused now: one more before a step pauses, one less
    /// at each exchange that wins a place out of its pause — a cancel included.
    paused_now: AtomicU32,
    /// The fact `power.low_power_mode`: 0 absent, 1 off, 2 on.
    low_power: AtomicU8,
    /// The fact `power.thermal_state`, by `thermal_code`.
    thermal: AtomicU8,
    respect_energy: AtomicBool,
    pause_at_thermal: AtomicU8,
    /// The host stops: the energy pauses nothing any more (`lift_pause_for_the_stop`).
    host_stops: AtomicBool,
    overruns_before_demotion: AtomicU32,
    /// The lists of resumes.
    resumes: Resumes,
    overflowed: AtomicU64,
    registry_gone: AtomicU64,
    step_overruns: AtomicU64,
    demotions: AtomicU64,
    last_overran: AtomicRefCell<Option<&'static str>>,
    /// The steps, and the tasks posted `TaskTraits::waited`, the waited workers played.
    waited_tasks_run: AtomicU64,
    /// The longest time between the post of a waited step and its start.
    waited_start_delay_ns_max: AtomicU64,
    /// The jobs sent back to the service past their budget on the waited workers.
    waited_demotions: AtomicU64,
}

impl JobTable {
    /// The reserves of `config`, for `participants` places of participants, `reserved`
    /// participants counted by the reserves (`reserve_participants`, the count the registry
    /// reads too) and `lanes` lanes: its values within the bounds of their declarations,
    /// which `Scheduler::start` checked first. Off the frame: at start.
    pub(crate) fn new(config: &JobConfig, participants: usize, reserved: u32, lanes: u32) -> Self {
        let participants = t3dd_base::saturated_u32(participants);
        let stepped = match config.job_slots {
            Count::Auto => config
                .job_slots_rule
                .places_within(reserved, TaskSettings::JOB_SLOTS_RANGE),
            Count::Set(slots) => slots,
        };
        // A job of a command that ends, or is parked, gives its place back to the registry
        // before the place of this reserve: each participant that may play a step at once
        // holds one more. `job.max_running`, which `t3dd_command`
        // declares, was checked within its bounds at start.
        let command = config.command_places.saturating_add(participants);
        let total = command.saturating_add(stepped);
        Self {
            places: (0..total).map(|_| CacheAligned(JobPlace::new())).collect(),
            command_places: command,
            free_command: crate::fixed::free_list(0..command),
            free_stepped: crate::fixed::free_list(command..total),
            paused: BoundedQueue::new(
                NonZeroUsize::new(total as usize).unwrap_or(NonZeroUsize::MIN),
            ),
            pause: AtomicBool::new(false),
            paused_now: AtomicU32::new(0),
            low_power: AtomicU8::new(0),
            thermal: AtomicU8::new(0),
            respect_energy: AtomicBool::new(config.respect_energy),
            pause_at_thermal: AtomicU8::new(thermal_code(Some(config.pause_at_thermal))),
            host_stops: AtomicBool::new(false),
            overruns_before_demotion: AtomicU32::new(config.step_overruns_before_demotion),
            resumes: Resumes::new(total as usize + lanes as usize + RETIREMENT_TOKENS),
            overflowed: AtomicU64::new(0),
            registry_gone: AtomicU64::new(0),
            step_overruns: AtomicU64::new(0),
            demotions: AtomicU64::new(0),
            last_overran: AtomicRefCell::new(None),
            waited_tasks_run: AtomicU64::new(0),
            waited_start_delay_ns_max: AtomicU64::new(0),
            waited_demotions: AtomicU64::new(0),
        }
    }

    /// The settings that move while it runs (`Scheduler::apply`, which checked them first).
    pub(crate) fn apply(shared: &Shared, config: &JobConfig) {
        let table = &shared.jobs;
        table
            .respect_energy
            .store(config.respect_energy, Ordering::Relaxed);
        table.pause_at_thermal.store(
            thermal_code(Some(config.pause_at_thermal)),
            Ordering::Relaxed,
        );
        table
            .overruns_before_demotion
            .store(config.step_overruns_before_demotion, Ordering::Relaxed);
        refresh_pause(shared);
    }

    /// A step, or a task of the reserve posted `TaskTraits::waited`, played by a waited worker
    /// (`waited_tasks_run`). One relaxed add.
    #[inline]
    pub(crate) fn waited_task_ran(&self) {
        self.waited_tasks_run.fetch_add(1, Ordering::Relaxed);
    }

    /// Its places: those of the jobs of the commands, then those of the jobs in steps.
    pub(crate) fn place_count(&self) -> usize {
        self.places.len()
    }

    #[inline]
    fn place(&self, place: u32) -> Option<&JobPlace> {
        self.places
            .get(usize::try_from(place).ok()?)
            .map(|held| &held.0)
    }

    /// Whether the job in steps of `place` was cancelled: two relaxed reads.
    #[inline]
    pub(crate) fn is_cancelled(&self, place: u32) -> bool {
        self.place(place).is_some_and(|held| {
            cancelled::<Hardware>(
                &held.cancel,
                generation_of(held.word.load(Ordering::Relaxed)),
            )
        })
    }

    /// The progress of the job of `place`.
    #[inline]
    pub(crate) fn publish_progress(&self, place: u32, ratio: f32, stage: &'static str) {
        if let Some(place) = self.place(place) {
            let permille = (ratio.clamp(0.0, 1.0) * PERMILLE_DONE).round();
            // In [0, 1000] once clamped: the conversion keeps it.
            place.permille.store(permille as u32, Ordering::Release);
            // Never lost: a reader holds the stage for one copy.
            put_cell(&place.stage, Some(stage));
        }
    }

    /// The tokens a full shelf refused and the steps past their budget, so far: what the pump
    /// of the topics compares at each service point, two reads (lot L5).
    pub(crate) fn overflow_counts(&self) -> (u64, u64) {
        (
            self.overflowed.load(Ordering::Relaxed),
            self.step_overruns.load(Ordering::Relaxed),
        )
    }

    /// The last job whose step passed its budget, read only when `task.step_overran` is told.
    pub(crate) fn last_overran(&self) -> Option<&'static str> {
        copy_cell(&self.last_overran)
    }

    /// What the jobs did, for `task.status`.
    pub(crate) fn status(&self) -> JobStatus {
        let total = t3dd_base::saturated_u32(self.places.len());
        let free = self.free_command.len() + self.free_stepped.len();
        JobStatus {
            command_places: self.command_places,
            stepped_places: total - self.command_places,
            in_use: total.saturating_sub(t3dd_base::saturated_u32(free)),
            paused: self.paused_now.load(Ordering::Acquire),
            background_paused: self.pause.load(Ordering::Acquire),
            paused_for_low_power: self.respect_energy.load(Ordering::Relaxed) && low_power(self),
            paused_for_heat: self.respect_energy.load(Ordering::Relaxed) && hot(self),
            overflowed: self.overflowed.load(Ordering::Relaxed),
            registry_gone: self.registry_gone.load(Ordering::Relaxed),
            step_overruns: self.step_overruns.load(Ordering::Relaxed),
            demotions: self.demotions.load(Ordering::Relaxed),
            last_overran: copy_cell(&self.last_overran),
            waited_tasks_run: self.waited_tasks_run.load(Ordering::Relaxed),
            waited_start_delay_ns_max: self.waited_start_delay_ns_max.load(Ordering::Relaxed),
            waited_jobs_demoted: self.waited_demotions.load(Ordering::Relaxed),
        }
    }
}

/// The thousandths of the whole a job done has progressed by: `t3dd_base::PERMILLE` as a
/// real, which holds it exactly (checked when this compiles).
const PERMILLE_DONE: f32 = {
    assert!(t3dd_base::PERMILLE < 1 << f32::MANTISSA_DIGITS);
    t3dd_base::PERMILLE as f32
};

/// Whether the energy asks the jobs of priority `Background` to pause, by the facts and the
/// settings: an absent fact pauses nothing, nor does any fact once the host stops.
fn pause_wanted(table: &JobTable) -> bool {
    !table.host_stops.load(Ordering::Relaxed)
        && table.respect_energy.load(Ordering::Relaxed)
        && (low_power(table) || hot(table))
}

/// The host stops: the pause of the energy is lifted, and none comes any more.
pub(crate) fn lift_pause_for_the_stop(shared: &Shared) {
    shared.jobs.host_stops.store(true, Ordering::Relaxed);
    refresh_pause(shared);
}

/// Whether the low power mode of the system is on.
fn low_power(table: &JobTable) -> bool {
    table.low_power.load(Ordering::Relaxed) == LOW_POWER_ON
}

/// Whether the thermal state is at or past `task.background.pause_at_thermal`.
fn hot(table: &JobTable) -> bool {
    // The stored values compare as their levels; 0, an absent fact, is never hot.
    let thermal = table.thermal.load(Ordering::Relaxed);
    thermal != 0 && thermal >= table.pause_at_thermal.load(Ordering::Relaxed)
}

/// Fixed (structure): the fact `power.low_power_mode` on.
const LOW_POWER_ON: u8 = 2;
/// Fixed (structure): the fact `power.low_power_mode` off.
const LOW_POWER_OFF: u8 = 1;

/// Computes the flag of the pause again; lowered, every place paused is resumed.
fn refresh_pause(shared: &Shared) {
    let table = &shared.jobs;
    if pause_wanted(table) {
        table.pause.store(true, Ordering::SeqCst);
    } else if table.pause.load(Ordering::SeqCst) {
        lift_pause::<Hardware>(&table.pause, || resume_paused(shared));
    }
}

/// The state of energy: at start and at each change of `power.*`.
pub(crate) fn set_energy_state(shared: &Shared, state: &EnergyState) {
    let table = &shared.jobs;
    let low_power = match state.low_power {
        None => 0,
        Some(false) => LOW_POWER_OFF,
        Some(true) => LOW_POWER_ON,
    };
    table.low_power.store(low_power, Ordering::Relaxed);
    table
        .thermal
        .store(thermal_code(state.thermal), Ordering::Relaxed);
    refresh_pause(shared);
}

/// Every place of the list of the pauses posted again.
fn resume_paused(shared: &Shared) {
    let table = &shared.jobs;
    while let Some(place) = table.paused.pop() {
        let Some(held) = table.place(place) else {
            continue;
        };
        // Out of the list before the look at its phase: a pause that comes after inscribes it
        // again.
        held.listed.store(false, Ordering::SeqCst);
        let now = held.word.load(Ordering::SeqCst);
        if phase_of(now) == PAUSED
            && held
                .word
                .compare_exchange(
                    now,
                    word(generation_of(now), QUEUED),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
        {
            table.paused_now.fetch_sub(1, Ordering::AcqRel);
            post_token(shared, place, generation_of(now), PostedBy::Other);
        }
    }
}

/// Posts `token` on `shelf`, a background shelf; refused, it waits in the list of resumes of
/// that shelf. Then who serves the shelf is told, when `tell`; a token of the shelf of the
/// waited steps is counted whatever `tell` says (P2).
pub(crate) fn post_background(
    shared: &Shared,
    shelf: Shelf,
    token: TaskRef,
    start: usize,
    tell: bool,
) {
    if shared.globals.push(shelf, token).is_err()
        && let Some(at) = resume_index(shelf)
    {
        shared.jobs.overflowed.fetch_add(1, Ordering::Relaxed);
        // In bounds: each constant `resume_index` gives is under `RESUMED_SHELVES` (compile check).
        let engine = EngineShelf {
            shared,
            shelf,
            list: &shared.jobs.resumes.lists[at],
        };
        overflow(&shared.jobs.resumes.counts[at], &engine, token.to_bits());
    }
    if shelf.is_waited() {
        waited_posted(shared, shelf, start, tell);
    } else if tell {
        notify_shelf(shared, shelf, start, false);
    }
}

/// A take on a global shelf: for a background shelf, one token of its list of resumes moved
/// back onto the room it made. A shelf of a frame gains no read.
#[inline]
pub(crate) fn take_shelf(shared: &Shared, shelf: Shelf) -> Option<TaskRef> {
    let Some(at) = resume_index(shelf) else {
        return shared.globals.pop(shelf);
    };
    // In bounds: each constant `resume_index` gives is under `RESUMED_SHELVES` (compile check).
    let engine = EngineShelf {
        shared,
        shelf,
        list: &shared.jobs.resumes.lists[at],
    };
    take_resumed(&shared.jobs.resumes.counts[at], &engine).map(TaskRef::from_bits)
}

/// The shelf of the next step of the job of `place`.
fn shelf_of_place(shared: &Shared, held: &JobPlace, command: bool) -> Shelf {
    let priority = priority_of(held.priority.load(Ordering::Relaxed));
    // A person waits — a job of a command declared `interactive`, a job in steps of the engine
    // of priority `Interactive`, such as the preparation of a module switched on —: the waited
    // workers, while one lives, until the job passes its budget on them, or its overruns send it
    // to the service, by the rule of the tasks posted
    // `TaskTraits::waited`.
    // A step of preparation goes to the shelf of preparation; a step a person
    // waits for keeps its waited workers: while helpers may take it under
    // the rule in force (`H > 0`), to the shelf of preparation a person waits for, which the
    // waited workers take first and the helpers besides; otherwise — no window, play at `off`,
    // the pressure `critical` — to the shelves of the waited steps, as any other.
    if !command && held.preparation.load(Ordering::Relaxed) {
        let waited = priority == JobPriority::Interactive
            && !held.demoted.load(Ordering::Relaxed)
            && shared.family_size(Family::Service) > 0;
        if waited {
            if shared.preparation.helpers_allowed_now() > 0 {
                return Shelf::PreparationWaited;
            }
            if let Some(shelf) = waited_shelf(shared, false) {
                return shelf;
            }
        }
        return Shelf::Preparation;
    }
    // Without a worker of service, an indivisible step goes to its own shelf whatever its
    // priority: the shelves of the waited steps are an attached participant's during a run too.
    if !command
        && held.indivisible.load(Ordering::Relaxed)
        && shared.family_size(Family::Service) == 0
    {
        return Shelf::Indivisible;
    }
    if priority == JobPriority::Interactive
        && !held.demoted.load(Ordering::Relaxed)
        && let Some(shelf) = waited_shelf(shared, held.blocking.load(Ordering::Relaxed))
    {
        return shelf;
    }
    let blocking = held.blocking.load(Ordering::Relaxed) && shared.family_size(Family::Service) > 0;
    if command {
        // A job of a command never runs on a frame worker.
        let band = match priority {
            JobPriority::Interactive => Band::Service,
            JobPriority::Normal | JobPriority::Background => Band::Deferred,
        };
        if blocking {
            Shelf::Blocking(band)
        } else {
            Shelf::Band(band)
        }
    } else if blocking {
        Shelf::Blocking(Band::Deferred)
    } else if held.indivisible.load(Ordering::Relaxed) {
        // An indivisible step — an `Interactive` one without a waited worker included — goes to
        // its own shelf: the workers of service, or, without any, an attached participant while
        // no run is open; never a frame worker, whose budget its one piece would pass
        // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
        Shelf::Indivisible
    } else if held.blocking.load(Ordering::Relaxed) || held.demoted.load(Ordering::Relaxed) {
        // A blocking step with no worker of service left goes to the band `Deferred`, which
        // an attached participant takes and a frame worker never does.
        Shelf::Band(Band::Deferred)
    } else {
        // The shelf of steps: the frame workers between two runs, the service always.
        Shelf::DeferredForFrame
    }
}

/// Who posts the next step of a job: what the post wakes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PostedBy {
    /// A thread that does not take it itself next: who serves the shelf is told.
    Other,
    /// A worker of service, after the step it played: it takes every background shelf itself,
    /// nobody is told — but the shelf of the waited steps, which it
    /// takes only while no waited worker is free.
    Service,
    /// A waited worker, after the step it played: it looks at the shelf of the waited steps
    /// itself next, before any sleep; another shelf is told.
    Waited,
}

impl PostedBy {
    /// Who the participant of `place` is, as a poster of the step it just played.
    fn of(shared: &Shared, place: usize) -> Self {
        match shared.slots[place].occupant() {
            Occupant::ServiceWorker => Self::Service,
            Occupant::WaitedWorker => Self::Waited,
            _ => Self::Other,
        }
    }

    /// Whether a post on `shelf` tells who serves it.
    fn tells(self, shelf: Shelf) -> bool {
        match (shelf, self) {
            (shelf, by) if shelf.is_waited() => by != Self::Waited,
            (_, by) => by != Self::Service,
        }
    }
}

/// Posts the token of the next step of the job of `place`, of generation `generation`; who
/// serves the shelf is told by the rule of `by`. A token of a shelf of the waited steps — the
/// steps of preparation a person waits for included — is dated, for the longest wait before its
/// start.
fn post_token(shared: &Shared, place: u32, generation: u64, by: PostedBy) {
    let Some(held) = shared.jobs.place(place) else {
        return;
    };
    let command = place < shared.jobs.command_places;
    let shelf = shelf_of_place(shared, held, command);
    if shelf.is_waited() || shelf == Shelf::PreparationWaited {
        // Never 0, which says « not dated »; read by the step that takes the token, after the
        // queue that carries it.
        held.waited_posted_at
            .store(shared.clock.now().0.max(1), Ordering::Relaxed);
    }
    let token = TaskRef::token(Token::Job {
        place,
        generation: generation & TOKEN_GENERATION_MASK,
    });
    post_background(shared, shelf, token, place as usize, by.tells(shelf));
}

/// Takes a free place of `free` and gives it the traits of its job: the place, its number and
/// the generation of its job, the one lookup of the place its caller starts from; the reserve
/// full, `None`.
fn claim<'a>(
    shared: &'a Shared,
    free: &BoundedQueue<u32>,
    traits: JobTraits,
) -> Option<(&'a JobPlace, u32, u64)> {
    let JobTraits {
        priority,
        blocking,
        indivisible,
        preparation,
    } = traits;
    let place = free.pop()?;
    let held = shared.jobs.place(place)?;
    let generation = generation_of(held.word.load(Ordering::Acquire));
    // The cancel names a generation: a new job is never cancelled by the old one's. The word
    // moved on by `end` before what is reset here: a reader of the progress that sees the
    // reset sees the word moved (the barrier faces the one of `job_state`).
    core::sync::atomic::fence(Ordering::Release);
    held.started.store(false, Ordering::Relaxed);
    held.permille.store(0, Ordering::Relaxed);
    put_cell(&held.stage, None);
    held.command_job.store(0, Ordering::Relaxed);
    held.overruns.store(0, Ordering::Relaxed);
    held.demoted.store(false, Ordering::Relaxed);
    held.sent_back.store(false, Ordering::Relaxed);
    held.waited_spent_ns.store(0, Ordering::Relaxed);
    held.waited_posted_at.store(0, Ordering::Relaxed);
    held.priority
        .store(priority_code(priority), Ordering::Relaxed);
    held.blocking.store(blocking, Ordering::Relaxed);
    held.indivisible.store(indivisible, Ordering::Relaxed);
    held.preparation
        .store(preparation && indivisible && !blocking, Ordering::Relaxed);
    Some((held, place, generation))
}

/// Drops every job in steps still in the table: the stop of the scheduler, once its workers
/// left. A job holds what may hold the scheduler — the registry of the commands, whose runner
/// holds the shared state —, so it never falls with the table: it falls here, and what it
/// guards gives its outcome as it drops. A step that still runs keeps its job, which it puts
/// back; a token posted for a job taken out finds its place empty and ends it. The job of a
/// command goes back to its registry, as one the runner refused because it stops: the host has
/// its end told there (`Registry::end_jobs_left`); its registry gone, it falls. At the stop only:
/// one walk of the places.
pub(crate) fn drop_left(shared: &Shared) {
    for held in &shared.jobs.places {
        let_go(held);
    }
}

/// Takes the job of `held`, if one is there, and lets it go because the scheduler stops: the job
/// of a command goes back to its registry, as `drop_left` says, any other falls.
fn let_go(held: &JobPlace) {
    match held.work.pop() {
        Some(Work::Command { task, registry }) => {
            if let Some(registry) = registry.upgrade() {
                registry.keep_job_of_a_stopped_runner(task, refusal(&TaskError::Stopping));
            }
        }
        left => drop(left),
    }
}

/// The job of `place`, put back after a step that answered `Continue`, is posted again — unless
/// a stop that does not wait was written, whose walk of the places may have passed already
/// (§3.13): the job put back, a barrier, then the stop read. Of the two barriers one comes
/// first: the walk finds the job, or the step reads the stop and lets the job go itself. Out of
/// line, so that a task that is no step pays nothing for it in the participant's loop.
///
/// `past_budget`: the name of the job and the time it spent on the waited workers past its
/// budget — sent back to the service before its post, only when it goes on.
#[inline(never)]
fn goes_on_unless_stopped(
    shared: &Shared,
    held: &JobPlace,
    place: u32,
    generation: u64,
    by: PostedBy,
    past_budget: Option<(&'static str, u64)>,
) {
    core::sync::atomic::fence(Ordering::SeqCst);
    if shared.stopping.load(Ordering::Relaxed) {
        let_go_at_the_stop(held, generation);
    } else {
        if let Some((name, spent_ns)) = past_budget {
            send_back_to_service(shared, held, name, spent_ns);
        }
        requeue(shared, held, place, generation, by);
    }
}

/// A step that answered `Continue` reads the stop written: it does not post its job again, and
/// takes it back from its place to let it go (`let_go`) — what it guards gives its outcome —,
/// unless the walk of the stop took it first. Its place leaves the phase of a step under way for
/// that of a job put back, never posted, as the walk of the stop leaves the others: once the
/// stop is written, `stepped_state` reads such a place as ended. Once per job, at the stop.
#[cold]
#[inline(never)]
fn let_go_at_the_stop(held: &JobPlace, generation: u64) {
    held.word.store(word(generation, QUEUED), Ordering::Release);
    let_go(held);
}

/// Puts `work` back in its place, empty while its step ran: never refused.
fn put_work(held: &JobPlace, work: Work) {
    let kept = held.work.push(work).is_ok();
    debug_assert!(kept, "the place of a job holds its one job");
}

/// Puts `work` in the place `claim` gave — empty, a free place holding no job — then posts its
/// first step. Its caller read no stop, and one may have been written since, whose walk of the
/// places passed already: the barriers of `goes_on_unless_stopped` face it here too. The stop
/// read, nothing is posted, and the work comes back to the caller, which refuses it, its place
/// free again — unless the walk took it first, which let it go as any job it finds.
#[must_use = "the work given back is refused to who asked it"]
fn start(
    shared: &Shared,
    held: &JobPlace,
    place: u32,
    generation: u64,
    work: Work,
) -> Option<Work> {
    put_work(held, work);
    core::sync::atomic::fence(Ordering::SeqCst);
    if shared.stopping.load(Ordering::Relaxed) {
        let back = held.work.pop();
        if back.is_some() {
            free_place(&shared.jobs, place);
        }
        return back;
    }
    requeue(shared, held, place, generation, PostedBy::Other);
    None
}

/// Takes a free place of `free` for `job`, a job in steps with `traits`, and posts its first
/// step: the one writing of the start of a job in steps (`spawn_stepped`, and the place of the
/// jobs of the commands the tests start one in).
///
/// # Errors
///
/// `task.job_table_full`; `task.stopping` when the stop was written since the caller read it.
fn claim_and_start(
    shared: &Shared,
    free: &BoundedQueue<u32>,
    traits: JobTraits,
    job: Box<dyn SteppedJob>,
) -> Result<JobHandle, TaskError> {
    let (held, place, generation) = claim(shared, free, traits).ok_or(TaskError::JobTableFull)?;
    match start(shared, held, place, generation, Work::Stepped(job)) {
        Some(_refused) => Err(TaskError::Stopping),
        None => Ok(JobHandle { place, generation }),
    }
}

/// Ends the job of `place` as `ending`: its place is free again, its end kept for its handle
/// in one write.
fn end(shared: &Shared, place: u32, ending: Ending) {
    let table = &shared.jobs;
    let Some(held) = table.place(place) else {
        return;
    };
    let generation = generation_of(held.word.load(Ordering::Acquire));
    held.ended.store(
        (generation << ENDING_BITS) | ending.bits(),
        Ordering::Release,
    );
    held.word
        .store(word(generation + 1, FREE), Ordering::Release);
    free_place(table, place);
}

/// Puts `place`, which holds no job any more, back in the free list `claim` took it from.
fn free_place(table: &JobTable, place: u32) {
    let free = if place < table.command_places {
        &table.free_command
    } else {
        &table.free_stepped
    };
    // The place came out of its free list: there is room for it.
    let _ = free.push(place);
}

/// Counts a step of `name` that ran `spent`, against the budget of a step: whether it
/// overran. A budget of zero is none: the period of the image is unknown.
fn count_step(shared: &Shared, name: &'static str, spent: NanoDuration) -> bool {
    let budget = NanoDuration(shared.tunables.step_budget_ns.load(Ordering::Relaxed));
    if budget.0 == 0 || spent <= budget {
        return false;
    }
    let table = &shared.jobs;
    table.step_overruns.fetch_add(1, Ordering::Relaxed);
    put_cell(&table.last_overran, Some(name));
    true
}

/// The start of a step of the job of `held` at `started`: a token posted on the shelf of the
/// waited steps gives its wait, kept when it is the longest. One read
/// for a step that is not waited; the exchange, and a maximum, only for a waited step.
///
/// The read before the exchange is safe: only the post of the token of this place writes the
/// date, before the token is pushed on its shelf, and only the participant that took the token
/// clears it, here; the next post of the place comes after this step answers. Nothing writes the
/// date between the read and the exchange.
#[inline]
fn waited_step_starts(shared: &Shared, held: &JobPlace, started: Nanos) {
    if held.waited_posted_at.load(Ordering::Relaxed) == 0 {
        return;
    }
    let posted = held.waited_posted_at.swap(0, Ordering::Relaxed);
    if posted != 0 {
        shared
            .jobs
            .waited_start_delay_ns_max
            .fetch_max(started.0.saturating_sub(posted), Ordering::Relaxed);
    }
}

/// A step of the job of `held` played on a waited worker, `spent` long:
/// counted, and its time added to the job's. Past `task.waited_job_budget_ms`, the time
/// the job spent: the caller sends it back to the service (`send_back_to_service`) only once it
/// knows the job goes on — never after its last step, nor when a stop lets it go. The step is
/// never cut: a job of one long step passes the budget by one step at most. Two writes of the
/// place, a read of the budget.
fn count_waited_step(shared: &Shared, held: &JobPlace, spent: NanoDuration) -> Option<u64> {
    shared.jobs.waited_task_ran();
    let total = held
        .waited_spent_ns
        .load(Ordering::Relaxed)
        .saturating_add(spent.0);
    // Only the participant that plays the step writes it: one step of a job at a time.
    held.waited_spent_ns.store(total, Ordering::Relaxed);
    let budget = shared.tunables.waited_budget_ns.load(Ordering::Relaxed);
    (total > budget).then_some(total)
}

/// The job `name` of `held`, which goes on, passed its budget on the waited workers with
/// `spent_ns`: its next steps go back to the service until its end, counted and said once.
fn send_back_to_service(shared: &Shared, held: &JobPlace, name: &'static str, spent_ns: u64) {
    // Its own mark: a job its overruns sent to the service at the same step is counted here too.
    held.demoted.store(true, Ordering::Relaxed);
    if !held.sent_back.swap(true, Ordering::Relaxed) {
        shared.jobs.waited_demotions.fetch_add(1, Ordering::Relaxed);
        demoted_from_the_waited_workers(name, spent_ns);
    }
}

/// Says once that the job `name` passed its budget on the waited workers. Off every image:
/// once per job.
#[cold]
#[inline(never)]
fn demoted_from_the_waited_workers(name: &'static str, spent_ns: u64) {
    t3dd_journal::journal!(
        info,
        crate::CHANNEL,
        t3dd_base::joined_text!(
            "the job {} spent {} ns on the waited workers, past `",
            crate::TaskSettings::WAITED_JOB_BUDGET_MS_NAME,
            "`: its next steps go back to the workers of service until its end"
        ),
        name,
        spent_ns
    );
}

/// Runs the step of the job of `place` whose token is `generation`, on participant
/// `participant`, in `band`, with the arena lent as `scratch`.
pub(crate) fn run_step(
    shared: &Shared,
    participant: usize,
    band: Band,
    scratch: &TaskScratch<'_>,
    place: u32,
    generation: u64,
) {
    let table = &shared.jobs;
    let Some(held) = table.place(place) else {
        return;
    };
    let now = held.word.load(Ordering::Acquire);
    if phase_of(now) != QUEUED || generation_of(now) & TOKEN_GENERATION_MASK != generation {
        return;
    }
    let generation = generation_of(now);
    let background = priority_of(held.priority.load(Ordering::Relaxed)) == JobPriority::Background;
    if background
        && !cancelled::<Hardware>(&held.cancel, generation)
        && table.pause.load(Ordering::SeqCst)
    {
        // Paused for energy: not run, not posted again until the pause is lifted — or until
        // it is cancelled.
        // Counted before the word says so: every exchange out of the pause comes after.
        table.paused_now.fetch_add(1, Ordering::AcqRel);
        match pause_unless_cancelled::<Hardware>(&held.word, &held.cancel, generation) {
            Paused::Stays => pause_place::<Hardware>(
                &table.pause,
                || {
                    // Inscribed already: the entry a cancel left in the list when it took the
                    // place out of its pause stays there, the place marked as listed; it serves
                    // this pause.
                    if !held.listed.swap(true, Ordering::SeqCst) {
                        let kept = table.paused.push(place).is_ok();
                        debug_assert!(kept, "the list of the pauses holds every place once");
                    }
                },
                || resume_paused(shared),
            ),
            Paused::Resumed => {
                table.paused_now.fetch_sub(1, Ordering::AcqRel);
                post_token(shared, place, generation, PostedBy::Other);
            }
            Paused::TakenByCancel => {}
        }
        return;
    }
    held.word
        .store(word(generation, RUNNING), Ordering::Release);
    let Some(work) = held.work.pop() else {
        end(shared, place, Ending::Finished);
        return;
    };
    // A worker of service takes every background shelf at any time: the token it posts again
    // after `Continue` it takes itself, nobody woken; a waited worker,
    // the shelf of the waited steps.
    let by = PostedBy::of(shared, participant);
    let waited = by == PostedBy::Waited;
    match work {
        Work::Command { task, registry } => {
            let Some(owner) = registry.upgrade() else {
                // The registry is gone: the job goes with it.
                table.registry_gone.fetch_add(1, Ordering::Relaxed);
                drop(task);
                end(shared, place, Ending::Finished);
                return;
            };
            let name = task.command();
            let started = shared.clock.now();
            waited_step_starts(shared, held, started);
            // The step under the catch of a panic, as a node's batch is (§3.24): the registry
            // catches its handler itself and answers its call, so that this one sees a panic of
            // the registry's own code only. A job that goes on is put back in its place within
            // the catch — the place, emptied for the step, has room —, so that the job the step
            // answers is never copied out of the catch: the step costs what it cost without it.
            let caught = std::panic::catch_unwind(AssertUnwindSafe(|| {
                match owner.step_job(task) {
                    JobPoll::Continue(task) => {
                        put_work(held, Work::Command { task, registry });
                        true
                    }
                    // Parked, the registry keeps it and gives it back to `spawn` at its wake.
                    JobPoll::Done | JobPoll::Parked => false,
                }
            }));
            drop(owner);
            let continues = match caught {
                Ok(continues) => continues,
                Err(payload) => {
                    command_step_panicked(shared, place, name, payload);
                    return;
                }
            };
            let spent = shared.clock.now().saturating_since(started);
            count_step(shared, name, spent);
            let past_budget = if waited {
                count_waited_step(shared, held, spent)
            } else {
                None
            };
            if continues {
                let past_budget = past_budget.map(|spent_ns| (name, spent_ns));
                goes_on_unless_stopped(shared, held, place, generation, by, past_budget);
            } else {
                end(shared, place, Ending::Finished);
            }
        }
        Work::Stepped(mut job) => {
            if cancelled::<Hardware>(&held.cancel, generation)
                && !held.started.load(Ordering::Relaxed)
            {
                // Never begun: taken out without running.
                ended_dropping(shared, place, job, Ending::Cancelled);
                return;
            }
            held.started.store(true, Ordering::Relaxed);
            let started = shared.clock.now();
            waited_step_starts(shared, held, started);
            let ctx = TaskContext {
                shared,
                participant,
                band,
                scratch,
                pooled: None,
                started: Some(started),
                node_rank: NodeRank::default(),
                version: 0,
                node: None,
                job: Some(place),
            };
            // The step under the catch of a panic, as a node's batch is (§3.24).
            let step = match std::panic::catch_unwind(AssertUnwindSafe(|| job.step(&ctx))) {
                Ok(step) => step,
                Err(payload) => {
                    stepped_step_panicked(shared, place, job, payload);
                    return;
                }
            };
            let name = job.name();
            let spent = shared.clock.now().saturating_since(started);
            // An indivisible step never runs on a frame worker, whose start of stages the budget
            // guards: it is neither counted nor demoted.
            let overran =
                !held.indivisible.load(Ordering::Relaxed) && count_step(shared, name, spent);
            let past_budget = if waited {
                count_waited_step(shared, held, spent).map(|spent_ns| (name, spent_ns))
            } else {
                None
            };
            demote_on_overruns(shared, held, name, overran);
            match step {
                JobStep::Continue => {
                    put_work(held, Work::Stepped(job));
                    goes_on_unless_stopped(shared, held, place, generation, by, past_budget);
                }
                JobStep::Done => {
                    let ending = Ending::of_cancel(cancelled::<Hardware>(&held.cancel, generation));
                    ended_dropping(shared, place, job, ending);
                }
            }
        }
    }
}

/// The step of the job of the command `name`, in `place`, panicked with `payload` (§3.13). The
/// registry catches a panic of the handler and answers the call itself: a panic that comes
/// here is one of the registry's own code, out of the handler — a defect of the engine. The job
/// went with it, dropped as the panic unwound through the registry, and nothing out of the job
/// can answer its call. The panic is written to the journal, the place of the scheduler ends in
/// fault, and the participant goes back to its loop. Off every image: once per job, at its
/// fault.
#[cold]
fn command_step_panicked(
    shared: &Shared,
    place: u32,
    name: &'static str,
    payload: Box<dyn Any + Send>,
) {
    t3dd_journal::journal!(
        error,
        crate::CHANNEL,
        "the registry panicked out of the handler of the command {} as it moved its job forward: a defect of the engine; the call stays without an answer, the job is lost, and the thread that played it goes on: {}",
        name,
        step_panic_message(payload.as_ref())
    );
    end(shared, place, Ending::Failed);
}

/// The step of the job in steps `job`, in `place`, panicked with `payload` (§3.13): the panic is
/// written to the journal, then the job is dropped — what it guards gives its outcome; past its
/// fault, a panic of its drop is caught too —, then its place ends in fault, so that its handle
/// reads `Failed { code: task.job_panicked }` even when it was cancelled, and the participant
/// goes back to its loop. Off every image: once per job, at its fault.
#[cold]
fn stepped_step_panicked(
    shared: &Shared,
    place: u32,
    job: Box<dyn SteppedJob>,
    payload: Box<dyn Any + Send>,
) {
    let name = job.name();
    t3dd_journal::journal!(
        error,
        crate::CHANNEL,
        "a step of the job in steps {} panicked; the job is dropped, and the thread that played it goes on: {}",
        name,
        step_panic_message(payload.as_ref())
    );
    if let Err(again) = std::panic::catch_unwind(AssertUnwindSafe(move || drop(job))) {
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            "the job in steps {} panicked again as it was dropped: {}",
            name,
            step_panic_message(again.as_ref())
        );
    }
    end(shared, place, Ending::Failed);
}

/// The job of `place` ended as `ending`: dropped under the catch of a panic, as its step was —
/// a fall that panics ends the job in fault, written to the journal, and the thread that played it
/// goes on —, then its place ended.
fn ended_dropping(shared: &Shared, place: u32, job: Box<dyn SteppedJob>, ending: Ending) {
    let name = job.name();
    let ending = match std::panic::catch_unwind(AssertUnwindSafe(move || drop(job))) {
        Ok(()) => ending,
        Err(payload) => {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "the job in steps {} panicked as it was dropped at its end; it ends in fault, and the thread that played it goes on: {}",
                name,
                step_panic_message(payload.as_ref())
            );
            Ending::Failed
        }
    };
    end(shared, place, ending);
}

/// The message of a panic of a step of a job. The stack the hook of panics kept for it is let
/// go: only a node keeps one.
fn step_panic_message(payload: &(dyn Any + Send)) -> &str {
    drop(crate::diagnostics::take_panic_stack());
    t3dd_base::panic_text(payload)
}

/// Counts an overrun of a job in steps in a row; past `task.step_overruns_before_demotion`,
/// the job goes to the service family until its end, written to the journal.
fn demote_on_overruns(shared: &Shared, held: &JobPlace, name: &'static str, overran: bool) {
    if !overran {
        held.overruns.store(0, Ordering::Relaxed);
        return;
    }
    let row = count_overrun(held);
    let most = shared.jobs.overruns_before_demotion.load(Ordering::Relaxed);
    if row >= most && !held.demoted.swap(true, Ordering::Relaxed) {
        shared.jobs.demotions.fetch_add(1, Ordering::Relaxed);
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the job in steps {} overran its step {} times in a row: the service family alone takes it until its end",
            name,
            row
        );
    }
}

/// Counts one overrun more in the row of `held`, and gives the row: saturated, it stays at the
/// most a `u32` holds while the overruns last.
fn count_overrun(held: &JobPlace) -> u32 {
    let row = held.overruns.load(Ordering::Relaxed).saturating_add(1);
    held.overruns.store(row, Ordering::Relaxed);
    row
}

/// The place of a job just started, or whose step answered `Continue`: queued, its token
/// posted at the end of its shelf (each job has its turn); who serves it told by the rule of
/// `by`.
fn requeue(shared: &Shared, held: &JobPlace, place: u32, generation: u64, by: PostedBy) {
    held.word.store(word(generation, QUEUED), Ordering::Release);
    post_token(shared, place, generation, by);
}

/// The job of a command `id` was cancelled by its registry, which told
/// the runner (`BackgroundRunner::cancelled`): paused for energy, it is queued again, so that
/// its last step sees the cancel and gives its place back. One bounded walk of the places of
/// the commands, stopped at the one that holds the job, possibly on a frame (a system's
/// `job.cancel`), without a lock.
fn command_job_cancelled(shared: &Shared, id: JobId) {
    let table = &shared.jobs;
    let code = id.raw().to_word();
    for (place, held) in (0..table.command_places).zip(table.places.iter()) {
        let now = held.word.load(Ordering::Acquire);
        if phase_of(now) == FREE || held.command_job.load(Ordering::Acquire) != code {
            continue;
        }
        let generation = generation_of(now);
        // The code read belongs to that generation: the word did not move meanwhile.
        if held.word.load(Ordering::Acquire) != now {
            continue;
        }
        if cancel_place::<Hardware>(&held.word, &held.cancel, generation) == Cancelled::Resumed {
            table.paused_now.fetch_sub(1, Ordering::AcqRel);
            post_token(shared, place, generation, PostedBy::Other);
        }
        return;
    }
}

/// The runner of the jobs of the commands: it holds the shared state of
/// the scheduler and a weak reference to the registry, which owns the runner.
pub struct JobRunner {
    shared: Arc<Shared>,
    registry: Weak<Registry>,
}

impl JobRunner {
    /// The runner over `shared`, for `registry`.
    pub(crate) fn new(shared: Arc<Shared>, registry: Weak<Registry>) -> Self {
        Self { shared, registry }
    }
}

/// What a refusal of `JobRunner::spawn` says: one message per cause.
fn refusal(error: &TaskError) -> CommandError {
    let message = match error {
        TaskError::JobTableFull => t3dd_base::message!(
            "the scheduler refused the job: the reserve of the jobs of the commands is full"
        ),
        _ => t3dd_base::message!(
            "the scheduler refused the job: {reason}",
            reason = error.to_string()
        ),
    };
    CommandError::new(error.code(), message)
}

impl BackgroundRunner for JobRunner {
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>> {
        let shared = &self.shared;
        let refuse = |task: JobTask, error: TaskError| {
            Box::new(SpawnRefused {
                task,
                error: refusal(&error),
            })
        };
        if shared.stopping.load(Ordering::Acquire) {
            return Err(refuse(job, TaskError::Stopping));
        }
        let priority = job.priority();
        // A job whose storage answers at once reads or writes on its thread: blocking.
        let blocking = self
            .registry
            .upgrade()
            .is_some_and(|registry| registry.storage().answers_at_once());
        let traits = JobTraits {
            priority,
            blocking,
            indivisible: false,
            preparation: false,
        };
        let Some((held, place, generation)) = claim(shared, &shared.jobs.free_command, traits)
        else {
            return Err(refuse(job, TaskError::JobTableFull));
        };
        held.command_job
            .store(job.id().raw().to_word(), Ordering::Release);
        let work = Work::Command {
            task: job,
            registry: Weak::clone(&self.registry),
        };
        match start(shared, held, place, generation, work) {
            Some(Work::Command { task, .. }) => Err(refuse(task, TaskError::Stopping)),
            _ => Ok(()),
        }
    }

    /// A refusal because the scheduler stops (`task.stopping`): the job refused keeps every
    /// point it could resume from.
    fn refused_for_stop(&self, error: &CommandError) -> bool {
        error.code() == crate::participant::codes::STOPPING
    }

    /// The registry cancelled `job`: paused for energy, it is queued again, so that its last
    /// step sees the cancel and gives its place back (`command_job_cancelled`).
    fn cancelled(&self, job: JobId) {
        command_job_cancelled(&self.shared, job);
    }

    /// The registry caught the panic of the handler of a job on this thread and wrote it to
    /// the journal: the stack the hook of panics kept for it is let go, as for any step of a
    /// job (`step_panic_message`). Once per panic, off every image.
    fn handler_panicked(&self) {
        drop(crate::diagnostics::take_panic_stack());
    }
}

/// Starts `job`, a job in steps, in a place of the jobs of the commands, at `priority`, its
/// steps blocking as those of a store that answers at once: what the steps of a job of a
/// command do to the scheduler, without a registry (`test_support::spawn_command_steps`).
///
/// # Errors
///
/// `task.job_table_full`, `task.stopping`.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub(crate) fn spawn_in_command_place(
    shared: &Shared,
    job: Box<dyn SteppedJob>,
    priority: JobPriority,
) -> Result<JobHandle, TaskError> {
    if shared.stopping.load(Ordering::Acquire) {
        return Err(TaskError::Stopping);
    }
    let traits = JobTraits {
        priority,
        blocking: true,
        indivisible: false,
        preparation: false,
    };
    claim_and_start(shared, &shared.jobs.free_command, traits, job)
}

/// What starts the jobs in steps of the engine: clonable, it holds the
/// shared state of the scheduler.
#[derive(Clone)]
pub struct JobSpawner {
    shared: Arc<Shared>,
}

impl JobSpawner {
    /// The spawner over `shared`.
    pub(crate) fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }

    /// Starts `job`: a place of the reserve, then its first step posted. The box is made by
    /// the caller, off the frame; nothing else allocates.
    ///
    /// # Errors
    ///
    /// `task.job_table_full`, `task.blocking_without_worker`, `task.stopping`.
    pub fn spawn_job(
        &self,
        job: Box<dyn SteppedJob>,
        traits: JobTraits,
    ) -> Result<JobHandle, TaskError> {
        spawn_stepped(&self.shared, job, traits)
    }

    /// Cancels the job of `handle`: it reads so by `TaskContext::is_cancelled` between two
    /// steps; a job never begun is taken out without running; a job paused for energy is
    /// queued again to see it. Whether it was still there; false once the stop of the scheduler
    /// is written, which lets every job go — a step under way still reads the cancel.
    pub fn cancel_job(&self, handle: JobHandle) -> bool {
        cancel_stepped(&self.shared, handle)
    }

    /// What the job of `handle` is now: `Queued` between two steps, `Running` while its step
    /// runs, `Paused` while energy holds it. Its end — `Finished`, `Cancelled`, or `Failed` when
    /// a step panicked, which wins over a cancel — reads as long as its place has not ended
    /// another job since; past that, the handle reads `Finished`. Once the stop of the scheduler
    /// is written, a step under way still reads `Running`; a job queued or paused, its end if one
    /// is written for it, `Finished` otherwise.
    pub fn job_state(&self, handle: JobHandle) -> SteppedJobState {
        stepped_state(&self.shared, handle)
    }
}

/// Starts `job`, a job in steps of the engine, on `shared`: the one writing of the post that
/// `JobSpawner::spawn_job` and `TaskOpener::spawn_job` call. The box is
/// made by the caller, off the frame; nothing else allocates.
///
/// # Errors
///
/// `task.job_table_full`, `task.blocking_without_worker`, `task.stopping`.
pub(crate) fn spawn_stepped(
    shared: &Shared,
    job: Box<dyn SteppedJob>,
    traits: JobTraits,
) -> Result<JobHandle, TaskError> {
    if shared.stopping.load(Ordering::Acquire) {
        return Err(TaskError::Stopping);
    }
    if traits.blocking && shared.family_size(Family::Service) == 0 {
        return Err(TaskError::BlockingWithoutWorker);
    }
    claim_and_start(shared, &shared.jobs.free_stepped, traits, job)
}

/// Cancels the job of `handle` on `shared` (`JobSpawner::cancel_job`, `TaskOpener::cancel_job`):
/// whether it was still there. Once the stop of the scheduler is written,
/// the cancel is still told — a step under way reads it by `TaskContext::is_cancelled`, and
/// its job ends `Cancelled` if it answers `Done` — but the call answers false: the stop lets go
/// every job it finds, run or not, so none is there any more for the scheduler to cancel; and a
/// job paused for energy is never posted again into a scheduler that no longer serves — taken
/// out of its pause by the cancel, it leaves the count of the paused jobs, and goes nowhere. A
/// cancel that races the write of the stop may still answer true.
pub(crate) fn cancel_stepped(shared: &Shared, handle: JobHandle) -> bool {
    let Some(held) = shared.jobs.place(handle.place) else {
        return false;
    };
    let told = cancel_place::<Hardware>(&held.word, &held.cancel, handle.generation);
    if shared.stopping.load(Ordering::Acquire) {
        if told == Cancelled::Resumed {
            shared.jobs.paused_now.fetch_sub(1, Ordering::AcqRel);
        }
        return false;
    }
    match told {
        Cancelled::Gone => false,
        Cancelled::Told => true,
        Cancelled::Resumed => {
            shared.jobs.paused_now.fetch_sub(1, Ordering::AcqRel);
            post_token(shared, handle.place, handle.generation, PostedBy::Other);
            true
        }
    }
}

/// What the job of `handle` is now, on `shared` (`JobSpawner::job_state`,
/// `TaskOpener::job_state`): the phase of its place while it holds it, read again after its
/// progress; its end afterwards. Once the stop of the scheduler is
/// written, a step under way still reads `Running`; a job queued or
/// paused — which the stop lets go without ending its place, so it would read so for ever —
/// reads its end when one is written for it, `Finished` otherwise. A read that races the write
/// of the stop may still read the phase before it.
pub(crate) fn stepped_state(shared: &Shared, handle: JobHandle) -> SteppedJobState {
    let Some(held) = shared.jobs.place(handle.place) else {
        return SteppedJobState::Finished;
    };
    let now = held.word.load(Ordering::Acquire);
    if generation_of(now) == handle.generation && phase_of(now) != FREE {
        let permille = held.permille.load(Ordering::Acquire);
        let stage = copy_cell(&held.stage);
        core::sync::atomic::fence(Ordering::Acquire);
        // Read again: the place taken by another job meanwhile, its progress is not this
        // one's; its phase is the one read last.
        let again = held.word.load(Ordering::Acquire);
        if generation_of(again) == handle.generation {
            let phase = phase_of(again);
            if phase == RUNNING {
                return SteppedJobState::Running { permille, stage };
            }
            if !shared.stopping.load(Ordering::Acquire) {
                return if phase == PAUSED {
                    SteppedJobState::Paused { permille, stage }
                } else {
                    // Posted, kept in a list of resumes, or between two steps.
                    SteppedJobState::Queued { permille, stage }
                };
            }
        }
    }
    let ended = held.ended.load(Ordering::Acquire);
    if ended >> ENDING_BITS != handle.generation {
        return SteppedJobState::Finished;
    }
    match ended & ENDING_MASK {
        ENDED_CANCELLED => SteppedJobState::Cancelled,
        ENDED_FAILED => SteppedJobState::Failed {
            code: crate::participant::codes::JOB_PANICKED,
        },
        _ => SteppedJobState::Finished,
    }
}

#[cfg(test)]
mod tests {
    use loom::sync::Arc;
    use loom::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use loom::thread;

    use super::{
        Cancelled, OverflowShelf, PAUSED, Paused, QUEUED, RUNNING, ResumeCounts, cancel_place,
        cancelled, lift_pause, overflow, pause_place, pause_unless_cancelled, take_resumed,
    };
    use crate::atomics::{Explored, checker, word};

    /// A shelf of one place and its list, as counters of the model checker.
    struct ModelShelf {
        shelf: AtomicU32,
        list: AtomicU32,
    }

    impl OverflowShelf for ModelShelf {
        fn push_shelf(&self, token: u64) -> Result<(), u64> {
            self.shelf
                .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
                .map(drop)
                .map_err(|_| token)
        }

        fn pop_shelf(&self) -> Option<u64> {
            self.shelf
                .compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst)
                .ok()
                .map(u64::from)
        }

        fn push_list(&self, _token: u64) {
            self.list.fetch_add(1, Ordering::SeqCst);
        }

        fn pop_list(&self) -> Option<u64> {
            self.list
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |held| {
                    held.checked_sub(1)
                })
                .ok()
                .map(u64::from)
        }
    }

    /// A token refused by a full shelf while a take empties it: once both are done, the token
    /// is on the shelf or taken, never left in the list over an empty shelf.
    #[test]
    fn job_resume_list_races_a_take() {
        checker().check(|| {
            let shelf = Arc::new(ModelShelf {
                shelf: AtomicU32::new(1),
                list: AtomicU32::new(0),
            });
            let counts = Arc::new(ResumeCounts::<Explored>::new());
            let taker = {
                let (shelf, counts) = (Arc::clone(&shelf), Arc::clone(&counts));
                thread::spawn(move || take_resumed(counts.as_ref(), shelf.as_ref()).is_some())
            };
            if shelf.push_shelf(2).is_err() {
                overflow(counts.as_ref(), shelf.as_ref(), 2);
            }
            let took = taker.join().unwrap_or(false);
            let left_in_list = shelf.list.load(Ordering::SeqCst);
            let on_shelf = shelf.shelf.load(Ordering::SeqCst);
            assert!(took, "the take found the shelf empty");
            assert!(
                left_in_list == 0 || on_shelf == 1,
                "a token left in the list over an empty shelf"
            );
        });
    }

    /// The word of a place whose job of generation 1 runs, the word of its cancel, and a thread
    /// that cancels that job.
    fn cancelling_the_first() -> (
        Arc<AtomicU64>,
        Arc<AtomicU64>,
        thread::JoinHandle<Cancelled>,
    ) {
        let word_of = Arc::new(AtomicU64::new(word(1, RUNNING)));
        let cancel = Arc::new(AtomicU64::new(0));
        let canceller = {
            let (word_of, cancel) = (Arc::clone(&word_of), Arc::clone(&cancel));
            thread::spawn(move || cancel_place::<Explored>(&word_of, &cancel, 1))
        };
        (word_of, cancel, canceller)
    }

    /// A cancel of the job of generation 1 races its end and a new job that takes the place
    /// and is never cancelled: the new job reads no cancel.
    #[test]
    fn job_cancel_never_reaches_the_next_job_of_its_place() {
        checker().check(|| {
            let (word_of, cancel, late) = cancelling_the_first();
            word_of.store(word(2, QUEUED), Ordering::SeqCst);
            assert!(late.join().is_ok());
            assert!(
                !cancelled::<Explored>(&cancel, 2),
                "the new job of the place was cancelled"
            );
        });
    }

    /// Two cancels, of the job of generation 1 and of the next that took the place, race:
    /// the cancel of the later job is never lost.
    #[test]
    fn job_late_cancel_never_hides_the_next() {
        checker().check(|| {
            let (word_of, cancel, late) = cancelling_the_first();
            // The job ends, the next takes the place and is cancelled.
            word_of.store(word(2, QUEUED), Ordering::SeqCst);
            assert_eq!(
                cancel_place::<Explored>(&word_of, &cancel, 2),
                Cancelled::Told
            );
            assert!(late.join().is_ok());
            assert!(
                cancelled::<Explored>(&cancel, 2),
                "the cancel of the later job was lost"
            );
        });
    }

    /// A cancel races a step that pauses for energy: the job is never
    /// left paused with its cancel, and its token is posted once.
    #[test]
    fn job_cancel_reaches_a_job_that_pauses() {
        checker().check(|| {
            let (word_of, cancel, canceller) = cancelling_the_first();
            let paused = pause_unless_cancelled::<Explored>(&word_of, &cancel, 1);
            let cancelled_with = canceller.join().unwrap_or(Cancelled::Gone);
            let posts = u32::from(paused == Paused::Resumed)
                + u32::from(cancelled_with == Cancelled::Resumed);
            assert_ne!(
                word_of.load(Ordering::SeqCst),
                word(1, PAUSED),
                "a cancelled job stays paused"
            );
            assert_eq!(
                posts, 1,
                "the token of the cancelled job posted {posts} times"
            );
        });
    }

    /// A place paused while the pause is lifted: once both are done, no place is left in the
    /// list of the pauses with the flag down.
    #[test]
    fn job_pause_races_its_lift() {
        checker().check(|| {
            let paused = Arc::new(AtomicBool::new(true));
            let list = Arc::new(AtomicU32::new(0));
            let resume = |list: &AtomicU32| {
                while list
                    .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |held| {
                        held.checked_sub(1)
                    })
                    .is_ok()
                {}
            };
            let lifter = {
                let (paused, list) = (Arc::clone(&paused), Arc::clone(&list));
                thread::spawn(move || lift_pause::<Explored>(&paused, || resume(&list)))
            };
            pause_place::<Explored>(
                &paused,
                || {
                    list.fetch_add(1, Ordering::SeqCst);
                },
                || resume(&list),
            );
            assert!(lifter.join().is_ok());
            assert_eq!(
                list.load(Ordering::SeqCst),
                0,
                "a place stays paused after the lift"
            );
        });
    }
}

#[cfg(test)]
mod bound_tests {
    use super::refusal;
    use crate::participant::TaskError;

    #[test]
    fn a_refused_job_says_its_cause() {
        let stops = refusal(&TaskError::Stopping).to_string();
        let full = refusal(&TaskError::JobTableFull).to_string();
        assert!(stops.contains(&TaskError::Stopping.to_string()), "{stops}");
        assert!(full.contains("is full"), "{full}");
        assert_ne!(stops, full);
    }
}

#[cfg(test)]
mod late_start_tests {
    use std::sync::Arc;

    use super::{JobPriority, JobStep, JobTraits, SteppedJob, claim_and_start};
    use crate::test_support::threadless_on_one_core;
    use crate::{SchedulerConfig, TaskContext, TaskError};

    /// A job that never runs, and is there as long as its mark is.
    struct Marked {
        _mark: Arc<()>,
    }

    impl SteppedJob for Marked {
        fn step(&mut self, _: &TaskContext<'_>) -> JobStep {
            JobStep::Done
        }
    }

    /// A start that read no stop, then finds the stop written and its walk of the places over: the
    /// job is refused and falls, its place free again. The order is forced: the whole stop passes
    /// between the look of `spawn_stepped` and the rest of its work. Fault posed: the stop not read
    /// again once the job is in its place → the job stays there, which nobody takes out.
    #[test]
    fn a_job_put_in_its_place_behind_the_stop_is_refused_and_falls() {
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        let _report = scheduler.stop_here();
        let shared = &scheduler.shared;
        let mark = Arc::new(());
        let job = Box::new(Marked {
            _mark: Arc::clone(&mark),
        });
        let traits = JobTraits {
            priority: JobPriority::Normal,
            blocking: false,
            indivisible: false,
            preparation: false,
        };
        let free = shared.jobs.free_stepped.len();
        let started = claim_and_start(shared, &shared.jobs.free_stepped, traits, job);
        assert!(matches!(started, Err(TaskError::Stopping)));
        assert_eq!(Arc::strong_count(&mark), 1, "the job outlived the stop");
        assert_eq!(shared.jobs.free_stepped.len(), free, "its place is free");
    }
}

#[cfg(test)]
mod overrun_tests {
    use core::sync::atomic::Ordering;

    use super::{JobPlace, count_overrun};

    /// A row of overruns as long as a count holds stays there, and never panics.
    #[test]
    fn a_row_of_overruns_saturates() {
        let held = JobPlace::new();
        held.overruns.store(u32::MAX, Ordering::Relaxed);
        assert_eq!(count_overrun(&held), u32::MAX);
        assert_eq!(held.overruns.load(Ordering::Relaxed), u32::MAX);
    }
}

#[cfg(test)]
mod energy_tests {
    use t3dd_topology::ThermalLevel;

    use super::{THERMAL_LEVELS, priority_code, priority_of, thermal_code, thermal_of};

    /// Each priority comes back from its stored value, and two priorities never share one.
    #[test]
    fn every_priority_comes_back_from_its_value() {
        use t3dd_command::JobPriority;

        let all = [
            JobPriority::Interactive,
            JobPriority::Normal,
            JobPriority::Background,
        ];
        for priority in all {
            assert_eq!(priority_of(priority_code(priority)), priority);
        }
        let mut codes = all.map(priority_code);
        codes.sort_unstable();
        assert!(codes.windows(2).all(|pair| pair[0] != pair[1]), "{codes:?}");
    }

    /// Each thermal level comes back from its stored value, in their order, and the value of
    /// an absent fact is none.
    #[test]
    fn every_thermal_level_comes_back_from_its_value() {
        for level in THERMAL_LEVELS {
            assert_eq!(thermal_of(thermal_code(Some(level))), Some(level));
        }
        assert_eq!(thermal_of(thermal_code(None)), None);
        let codes = THERMAL_LEVELS.map(|level| thermal_code(Some(level)));
        assert!(codes.is_sorted(), "{codes:?}");
        // Each level at its rank, the ranks told by a match without a joker: a level added
        // to the scale fails to build here, and one left out of the list, even in the
        // middle, puts the others out of their rank.
        let rank = |level: ThermalLevel| match level {
            ThermalLevel::Cool => 0,
            ThermalLevel::Warm => 1,
            ThermalLevel::Hot => 2,
            ThermalLevel::Overheat => 3,
        };
        assert_eq!(THERMAL_LEVELS.len(), rank(ThermalLevel::Overheat) + 1);
        for (at, level) in THERMAL_LEVELS.into_iter().enumerate() {
            assert_eq!(rank(level), at, "{level:?}");
        }
    }
}

#[cfg(test)]
pub(crate) mod panic_tests {
    use std::backtrace::Backtrace;

    use t3dd_command::BackgroundRunner;

    use crate::SchedulerConfig;
    use crate::test_support::threadless_on_one_core;

    /// This thread taken off the capture of stacks when it drops, even past a panic.
    struct CaptureOn;

    impl Drop for CaptureOn {
        fn drop(&mut self) {
            crate::diagnostics::capture_for_this_thread(None);
        }
    }

    /// Runs `run` on this thread capturing the stacks of its panics, as a thread of the
    /// scheduler does: what it gives, and the stack its panics left on the thread, if any.
    pub(crate) fn stack_left_by<R>(run: impl FnOnce() -> R) -> (R, Option<Backtrace>) {
        crate::diagnostics::install_panic_hook();
        let switch = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(true));
        crate::diagnostics::capture_for_this_thread(Some(&switch));
        let _on = CaptureOn;
        let given = run();
        (given, crate::diagnostics::take_panic_stack())
    }

    /// The registry caught the panic of a handler on this thread and told the runner: the
    /// stack the hook kept for that panic is let go, not kept until the next panic.
    #[test]
    fn a_stack_the_registry_caught_is_let_go() {
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        let runner = scheduler.job_runner(std::sync::Weak::new());
        let (caught, left) = stack_left_by(|| {
            let caught = std::panic::catch_unwind(|| panic!("a handler of the test panics"));
            runner.handler_panicked();
            caught
        });
        assert!(caught.is_err());
        assert!(
            left.is_none(),
            "the stack of a panic the registry caught outlives it"
        );
    }

    /// A refusal because the scheduler stops says a stop; a refusal of a full table does not
    /// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[test]
    fn a_refusal_says_a_stop_by_its_code() {
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        let runner = scheduler.job_runner(std::sync::Weak::new());
        assert!(runner.refused_for_stop(&super::refusal(&crate::TaskError::Stopping)));
        assert!(!runner.refused_for_stop(&super::refusal(&crate::TaskError::JobTableFull)));
    }
}
