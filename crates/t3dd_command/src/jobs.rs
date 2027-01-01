//! The background jobs (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1, §3.18.6): one model for every long
//! action. A job runs on the scheduler of the engine through `BackgroundRunner`, never on a
//! thread of its own and never in a frame; its state is a word the job moves forward, read
//! without a lock. A job is cancelled honestly, pauses and resumes in the process
//! (`resumable = in_process`), or resumes from a checkpoint after a relaunch
//! (`resumable = checkpoint`). The last `job.finished_kept` ends are kept.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering, fence};
use std::num::NonZeroU32;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NS_PER_MS, RawHandle, TickIndex, TrackId};
use t3dd_collections::BoundedQueue;
use t3dd_reflect::Reflect;

use crate::codes;
use crate::context::{CallSite, ControlCtx, DestroyCtx, JobCtx, ObserveCtx, PersistCtx};
use crate::decl::{CommandDecl, Entry, JobPriority, JobStep};
use crate::envelope::{Envelope, Status, Warnings};
use crate::error::{CommandError, built};
use crate::events::CoreTopic;
use crate::ids::{InvocationId, JobId};
use crate::persist::{
    self, FileWrite, PersistOptions, StorageCalls, StorageLog, StoragePath, StorageReads,
    StorageRoot, StorageWake,
};
use crate::registry::{NO_SLEEPER_DUE, Registry};
use crate::settings::{LiveSettings, PERMILLE_WHOLE, PersistSync};

mod at_the_stop;

/// The state of a job, as `job.status` reads it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum JobState {
    /// The place is free.
    Free,
    /// Running.
    Running,
    /// Paused: the scheduler does not take it.
    Paused,
    /// Finished, its result written.
    Finished,
    /// Failed.
    Failed,
    /// Cancelled.
    Cancelled,
    /// Done, its end posted to a boundary or to the service lot, not yet applied: too late
    /// to cancel.
    Finishing,
}

t3dd_base::define_choice_table!(pub(crate) JobState {
    Free,
    Running,
    Paused,
    Finished,
    Failed,
    Cancelled,
    Finishing
} read byte);

impl JobState {
    /// The state of the word `word`; `Free` for a word no state has.
    fn from_word(word: u8) -> Self {
        Self::from_byte(word).unwrap_or(Self::Free)
    }

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "unknown",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Finishing => "finishing",
        }
    }

    /// Whether the job is over.
    pub const fn is_over(self) -> bool {
        matches!(self, Self::Finished | Self::Failed | Self::Cancelled)
    }
}

/// One place of the table of jobs.
struct JobSlot {
    generation: AtomicU32,
    state: AtomicU8,
    cancel: AtomicBool,
    /// Its end is told, or being told: told once, whichever of a step and the stop comes first.
    end_told: AtomicBool,
    pause: AtomicBool,
    progress: AtomicU32,
    stage: AtomicU32,
    command: AtomicU32,
    /// The word of the client that started it (`Envelope::client`), 0 for none told apart.
    client: AtomicU64,
    ended: AtomicU64,
    /// An operation of storage the job waits on has ended: set by the service of storage,
    /// read by the job as it parks.
    storage_woken: AtomicBool,
    /// A wake that is not of the storage came (a sleep due, an answer, room made), since the
    /// last step began: raised by `wake_job` before `storage_woken`, lowered by the holder of
    /// the task alone. What a job resumed, asleep while its old point is erased, reads: its
    /// sleep is woken once, never a storage answer taken for it.
    sleep_woken: AtomicBool,
    /// The generation of the job listed among the ends waiting for room of its track, 0
    /// for none: at most one entry per job. Raised by the job as it lists itself, lowered by
    /// the end of the boundary that takes the entry out; a job of a later generation is never
    /// read as listed.
    room_listed: AtomicU32,
    /// The step its job sleeps until on the track `asleep_on` (`Registry::sleep_until`);
    /// `NO_SLEEPER_DUE` when it sleeps until no step. One writer, the job of the place: its
    /// sleep, the beginning of each of its steps, its end (`close_job`); the boundary only
    /// reads it, then the generation (`Registry::wake_due_sleepers`). The taking of the
    /// place does not touch it: the first step of the new job sets it back.
    asleep_until: AtomicU64,
    /// The number of the track its job sleeps on, written before `asleep_until`.
    asleep_on: AtomicU16,
    parked: BoundedQueue<JobTask>,
    /// The rank of the code of its failure (`Registry::code_rank`), `NO_CODE` without:
    /// set once by whoever ends the job, a frame included, read without a lock.
    error_rank: AtomicU32,
    /// The final envelope, for the result `job.status` gives: kept by the endpoint when it
    /// takes the envelope out (`take_outbound`), never by a frame; read by the caller's
    /// thread.
    /// With the job it ends: a place taken again is never read as its old job, and no
    /// frame ever empties it.
    outcome: std::sync::Mutex<Option<(JobId, Box<Envelope>)>>,
}

impl JobSlot {
    /// Forgets a wake that came before this step, the one every wake raises: written only
    /// when it is up. Who raises it: `take_up_woken`, before it looks for the task, for
    /// `wake_job_for_storage` (the service of storage) and for `wake_job` (the boundary of a
    /// track that wakes its sleepers, the answers of a script, room made for an end, the owner
    /// of a command whose job waits for a process), which
    /// raises `sleep_woken` first; who lowers it: only the holder of the task, here. Read up, it is lowered as before (a
    /// wake raised between the read and the write was forgotten as much by the write
    /// alone); read down, writing nothing is writing down at the read, and a wake raised
    /// after stays up, as it did after the write alone.
    /// Its write is in the one order of the wakes, with theirs: a wake it covers without having
    /// read it (raised between the read and the write) is before it in that order, and what
    /// was written before that wake, a sleep due included (`sleep_woken`), is seen by the
    /// reads of the same order that follow (`clear_resumed_point`, the queue of the track of an
    /// end that waits for room).
    fn forget_storage_wake(&self) {
        if self.storage_woken.load(Ordering::Relaxed) {
            self.storage_woken.store(false, Ordering::SeqCst);
        }
    }

    /// Forgets a wake of a sleep that came before this step: written only when it is up, as
    /// `forget_storage_wake`.
    fn forget_sleep_wake(&self) {
        if self.sleep_woken.load(Ordering::Relaxed) {
            self.sleep_woken.store(false, Ordering::SeqCst);
        }
    }

    /// Keeps `envelope` as the final envelope of the job, in place of the one kept before.
    fn keep_outcome(&self, job: JobId, envelope: Box<Envelope>) {
        if let Ok(mut outcome) = self.outcome.lock() {
            *outcome = Some((job, envelope));
        }
    }

    /// Whether the final envelope of `job` is kept.
    fn has_outcome(&self, job: JobId) -> bool {
        self.outcome
            .lock()
            .is_ok_and(|outcome| outcome.as_ref().is_some_and(|(kept, _)| *kept == job))
    }
}

/// Fixed (structure): the word of a place being taken, past the words of the states: its
/// generation changes before it shows `Running`, so that an old handle never reads the new
/// job.
const CLAIMING: u8 = 7;

/// Fixed (structure): the word of a place reserved for a job not yet started: neither free
/// nor a job, read as unknown by `job.list` and `job.status` until the start.
const RESERVED: u8 = 8;

/// The table of jobs: fixed places, a state word each.
pub(crate) struct JobTable {
    slots: Box<[JobSlot]>,
    /// The places it was made with, one per slot.
    places: core::num::NonZeroUsize,
    ends: AtomicU64,
    /// The jobs running or paused: at most `job.max_running`.
    running: AtomicU32,
    /// The host stops and waits for its jobs (`Registry::cancel_jobs_for_the_stop`): the end of
    /// each wakes the service.
    stop_waits: AtomicBool,
    /// For the tests: called by a step that pauses its job, after its test of a cancel and
    /// before the task is kept aside.
    #[cfg(test)]
    pub(crate) before_paused_kept: std::sync::OnceLock<StepHook>,
    /// For the tests: called by the pass that erases the old point of a job resumed, between
    /// its forgetting of a wake of the storage and its reading of a wake of its sleep.
    #[cfg(test)]
    pub(crate) between_wakes_of_clearing: std::sync::OnceLock<StepHook>,
    /// For the tests: called by a step or a pass that keeps its job aside for a sleep, after
    /// its read of the cancel and before the keeping.
    #[cfg(test)]
    pub(crate) before_sleep_kept: std::sync::OnceLock<StepHook>,
    /// For the tests: called by a boundary that wakes a sleeper, between its read of the
    /// state of the place and its read of the generation.
    #[cfg(test)]
    pub(crate) between_sleep_and_generation: std::sync::OnceLock<PlaceHook>,
    /// For the tests: called at each `SleepPoint` of a sleep and of a boundary that takes the
    /// sleepers arrived.
    #[cfg(test)]
    pub(crate) at_sleep_point: std::sync::OnceLock<SleepPointHook>,
    /// For the tests: the moment a resume of a checkpoint panics, once, as the word of a
    /// `ResumePanic`; zero, never.
    #[cfg(test)]
    resume_panics: AtomicU8,
}

/// A call a test places within a step of a job.
#[cfg(test)]
pub(crate) type StepHook = Box<dyn Fn(&Registry, JobId) + Send + Sync>;

/// A call a test places within a boundary that wakes a sleeper: between its read of the
/// state of the place (given by its number) and its read of the generation.
#[cfg(test)]
pub(crate) type PlaceHook = Box<dyn Fn(&Registry, u32) + Send + Sync>;

/// A call a test places at the points of a sleep and of a boundary that takes its arrival.
#[cfg(test)]
pub(crate) type SleepPointHook = Box<dyn Fn(&Registry, SleepPoint) + Send + Sync>;

/// For the tests: a point between two writes or reads a sleep (`sleep_until`) and a boundary
/// (`wake_due_sleepers`) share, where the other may run whole.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SleepPoint {
    /// In a sleep, its state written, before the bit of its place is raised.
    StateWritten,
    /// In a sleep, after the bit of its place is raised, before its deposit, if it makes one.
    BitRaised,
    /// In a sleep, its place in the arrivals, before the step of the track is lowered.
    Deposited,
    /// In a boundary, the step of the arrivals read as reached, before it is raised to none.
    StepRead,
    /// In a boundary, after that step is raised to none, before the arrivals are counted.
    StepRaised,
    /// In a boundary, an arrival taken out, before the bit of its place is lowered.
    ArrivalTaken,
    /// In a boundary, after that bit is lowered, before the state of the place is read.
    BitLowered,
    /// In a boundary, the state of the place read, before its entry is set.
    StateRead,
    /// In a boundary, that entry set, before the next arrival.
    EntrySet,
}

/// For the tests: where a resume of a checkpoint panics.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub(crate) enum ResumePanic {
    /// In the resume, right after the point is read.
    AfterRead = 1,
    /// At the head of the writing of the arguments of a job in JSON, wherever it is called.
    InArgs = 2,
    /// At the head of the erasing of the old point, before it is asked of the storage.
    InClearing = 3,
}

impl JobTable {
    /// Its places: one per job running or kept, what a list of one entry per job holds.
    pub(crate) fn places(&self) -> core::num::NonZeroUsize {
        self.places
    }

    pub(crate) fn new(places: core::num::NonZeroUsize) -> Self {
        Self {
            slots: (0..places.get())
                .map(|_| JobSlot {
                    generation: AtomicU32::new(0),
                    state: AtomicU8::new(JobState::Free.byte()),
                    cancel: AtomicBool::new(false),
                    end_told: AtomicBool::new(false),
                    pause: AtomicBool::new(false),
                    progress: AtomicU32::new(0),
                    stage: AtomicU32::new(0),
                    command: AtomicU32::new(0),
                    client: AtomicU64::new(0),
                    ended: AtomicU64::new(0),
                    storage_woken: AtomicBool::new(false),
                    sleep_woken: AtomicBool::new(false),
                    room_listed: AtomicU32::new(0),
                    asleep_until: AtomicU64::new(NO_SLEEPER_DUE),
                    asleep_on: AtomicU16::new(0),
                    parked: BoundedQueue::new(core::num::NonZeroUsize::MIN),
                    error_rank: AtomicU32::new(crate::record::NO_CODE),
                    outcome: std::sync::Mutex::new(None),
                })
                .collect(),
            places,
            ends: AtomicU64::new(0),
            running: AtomicU32::new(0),
            stop_waits: AtomicBool::new(false),
            #[cfg(test)]
            before_paused_kept: std::sync::OnceLock::new(),
            #[cfg(test)]
            between_wakes_of_clearing: std::sync::OnceLock::new(),
            #[cfg(test)]
            before_sleep_kept: std::sync::OnceLock::new(),
            #[cfg(test)]
            between_sleep_and_generation: std::sync::OnceLock::new(),
            #[cfg(test)]
            at_sleep_point: std::sync::OnceLock::new(),
            #[cfg(test)]
            resume_panics: AtomicU8::new(0),
        }
    }

    /// For the tests: the next time a resume reaches `at`, it panics, once.
    #[cfg(test)]
    pub(crate) fn panic_once_at(&self, at: ResumePanic) {
        self.resume_panics.store(at as u8, Ordering::Release);
    }

    /// For the tests: panics when a test chose `at`, and forgets the choice.
    #[cfg(test)]
    fn panic_if_chosen(&self, at: ResumePanic) {
        if self
            .resume_panics
            .compare_exchange(at as u8, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            panic!("a resume of the test panics");
        }
    }

    /// For the tests: whether a wake reached the job `id` (`Registry::wake_job`) since the
    /// last call, and forgets it.
    #[cfg(test)]
    pub(crate) fn take_wake(&self, id: JobId) -> bool {
        self.slot(id)
            .is_some_and(|slot| slot.storage_woken.swap(false, Ordering::AcqRel))
    }

    /// The place of number `place`, whatever its job.
    fn slot_at(&self, place: u32) -> Option<&JobSlot> {
        self.slots.get(usize::try_from(place).ok()?)
    }

    fn slot(&self, id: JobId) -> Option<&JobSlot> {
        let slot = self.slot_at(id.raw().index())?;
        (slot.generation.load(Ordering::Acquire) == id.raw().generation().get()).then_some(slot)
    }

    /// Takes a place for a new job, when fewer than `max_running` run: a free place, or
    /// the oldest end beyond the `kept` ends. Allocates nothing.
    fn claim(&self, kept: u32, max_running: u32) -> Option<JobId> {
        self.running
            .try_update(Ordering::AcqRel, Ordering::Acquire, |running| {
                (running < max_running).then_some(running + 1)
            })
            .ok()?;
        let claimed = self.take_place(kept);
        if claimed.is_none() {
            self.running.fetch_sub(1, Ordering::AcqRel);
        }
        claimed
    }

    /// The jobs of the table, running, paused or among the ends kept.
    pub(crate) fn listed(&self) -> impl Iterator<Item = JobId> + '_ {
        self.slots.iter().enumerate().filter_map(|(rank, slot)| {
            if JobState::from_word(slot.state.load(Ordering::Acquire)) == JobState::Free {
                return None;
            }
            let generation = NonZeroU32::new(slot.generation.load(Ordering::Acquire))?;
            Some(JobId::from_raw(RawHandle::new(
                u32::try_from(rank).ok()?,
                generation,
            )))
        })
    }

    /// Starts a place reserved: its job runs. `None` when the place is not reserved.
    fn start_reserved(&self, place: ReservedPlace) -> Option<JobId> {
        let id = place.id();
        self.slot(id)?
            .state
            .compare_exchange(
                RESERVED,
                JobState::Running.byte(),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .ok()?;
        Some(id)
    }

    /// Gives a place reserved back, free: from its reserved word only.
    fn give_back(&self, place: ReservedPlace) {
        self.free_from(place.id(), RESERVED);
    }

    /// Frees the place of a job the runner refused before it ever ran.
    fn free_unrun(&self, id: JobId) {
        self.free_from(id, JobState::Running.byte());
    }

    /// Frees the place of `id` from the state `from` only: one job less runs.
    fn free_from(&self, id: JobId, from: u8) {
        if let Some(slot) = self.slot(id)
            && slot
                .state
                .compare_exchange(
                    from,
                    JobState::Free.byte(),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
        {
            self.release();
        }
    }

    /// One job less runs; never below zero.
    fn release(&self) {
        let previous = self
            .running
            .try_update(Ordering::AcqRel, Ordering::Acquire, |running| {
                running.checked_sub(1)
            });
        debug_assert!(previous.is_ok(), "a job ended that never started");
    }

    fn take_place(&self, kept: u32) -> Option<JobId> {
        let kept = usize::try_from(kept).unwrap_or(usize::MAX);
        // A lost race on a place scans again; each scan sees the table move forward.
        for _ in 0..self.slots.len() {
            let mut free = None;
            let mut ended = 0_usize;
            let mut oldest: Option<(usize, u64, u8)> = None;
            for (rank, slot) in self.slots.iter().enumerate() {
                let word = slot.state.load(Ordering::Acquire);
                let state = JobState::from_word(word);
                // Free is its own word: a place being taken (`CLAIMING`) is not free.
                if word == JobState::Free.byte() {
                    free.get_or_insert(rank);
                } else if state.is_over() {
                    ended += 1;
                    let at = slot.ended.load(Ordering::Acquire);
                    if oldest.is_none_or(|(_, first, _)| at < first) {
                        oldest = Some((rank, at, word));
                    }
                }
            }
            let (rank, current) = match (free, oldest) {
                (Some(rank), _) => (rank, JobState::Free.byte()),
                (None, Some((rank, _, word))) if ended > kept => (rank, word),
                _ => return None,
            };
            let slot = &self.slots[rank];
            if slot
                .state
                .compare_exchange(current, CLAIMING, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                continue;
            }
            slot.error_rank
                .store(crate::record::NO_CODE, Ordering::Release);
            slot.cancel.store(false, Ordering::Release);
            slot.end_told.store(false, Ordering::Release);
            slot.pause.store(false, Ordering::Release);
            slot.progress.store(0, Ordering::Release);
            slot.stage.store(0, Ordering::Release);
            let generation = slot
                .generation
                .fetch_add(1, Ordering::AcqRel)
                .wrapping_add(1)
                .max(1);
            slot.generation.store(generation, Ordering::Release);
            slot.state.store(RESERVED, Ordering::Release);
            let index = u32::try_from(rank).ok()?;
            return Some(JobId::from_raw(RawHandle::new(
                index,
                NonZeroU32::new(generation)?,
            )));
        }
        None
    }
}

/// What a job knows of itself between two steps.
pub struct JobControl {
    pub(crate) id: JobId,
    pub(crate) resumed_stage: u32,
    pub(crate) resumed_state: Vec<u8>,
    pub(crate) args_json: Vec<u8>,
    /// The operations of storage of the running step, kept for its replay: boxed, so that
    /// the task the runner moves at each step stays small.
    pub(crate) storage: Box<StorageLog>,
    /// The call that started the job, and its track: what its events carry.
    pub(crate) invocation: InvocationId,
    pub(crate) track: TrackId,
    /// The job is done and its end waits for a place in the queue of its track.
    pub(crate) ending: bool,
    /// What the job keeps between its steps, in the process.
    pub(crate) state: Option<Box<dyn core::any::Any + Send>>,
    /// The step asked not to be taken again before a wake (`JobCtx::sleep`).
    pub(crate) sleeping: bool,
    /// The checkpoint the job writes: its own from its first write, erased at its last
    /// step.
    pub(crate) checkpoint: Option<StoragePath>,
    /// Its last step has begun, toward this state; and whether an answer an earlier step
    /// waited on is taken already.
    pub(crate) closing: Option<(JobState, bool)>,
    /// The scopes of the caller: what the job may do in its name, never more.
    pub(crate) grants: crate::endpoint::Grants,
    /// The handler it reruns started a job of its own: its answer stays `pending`.
    pub(crate) answers_pending: bool,
    /// The birth of its checkpoint, the first part of its name: drawn once.
    pub(crate) checkpoint_born: Option<i64>,
    /// What the housekeeping after its last checkpoint decided, kept until it is done.
    pub(crate) housekeeping: Option<Box<Housekeeping>>,
    /// A point of its own is written and durable: its write ended well, the sync of its
    /// folder included. What lets a job resumed erase its old point (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1).
    pub(crate) point_durable: bool,
    /// A wake came while its old point was being erased, the job asleep: its sleep is taken
    /// up at once once the erasing is done, never lost.
    pub(crate) woken_while_clearing: bool,
    /// Refused by a runner that stops (the engine stopping): its end keeps every point, its
    /// own and the old one of a resume, as a cancel does, and erases none (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1).
    pub(crate) stopped: bool,
    /// For the job of a command a provider inscribed: the number of its name in the table of
    /// names of the process, plus one; 0 for any other job (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1). A word, so that the task the runner moves at each step stays small.
    #[cfg(feature = "federation")]
    pub(crate) federated: u32,
    /// The call of the job is handed to the transport of its provider: what it waits for is
    /// the answer.
    #[cfg(feature = "federation")]
    pub(crate) handed: bool,
    /// Its step said that nothing changed: the job ends `unchanged` (the reading again of a
    /// catalogue that inscribes nothing new, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1).
    #[cfg(feature = "federation")]
    pub(crate) unchanged: bool,
}

/// What the housekeeping after a checkpoint chose, kept from the run that chose it to its
/// last: each run again of the step (its storage answered later) asks the storage the same
/// operations, its reads included, which the log answers as it did the first time; only the
/// choices are kept, whatever the table or the locks say meanwhile.
#[derive(Default)]
pub(crate) struct Housekeeping {
    /// The points of its folder it erases, marked as held until then.
    chosen: Option<Vec<StoragePath>>,
    /// What its harvest chose.
    harvest: HarvestChoices,
}

/// What a harvest chose, for the runs again of its step: the files of the root it visits,
/// and whether the lock of each was taken. No lock is kept: each is taken for one run and
/// given back at its end, a wait on the storage or a pause included.
#[derive(Default)]
struct HarvestChoices {
    visits: Option<Vec<Visit>>,
}

/// The harvest of the opening of a registry whose storage answers later
/// (`Registry::harvest_later`).
#[derive(Default)]
pub(crate) struct OpeningHarvest {
    /// Whether it is still to run, or to go on.
    due: AtomicBool,
    /// The answers it got and what it chose, from its first run to its end.
    run: std::sync::Mutex<Option<Box<(persist::StorageLog, HarvestChoices)>>>,
}

/// A file at the root of the checkpoints a harvest visits: the lock file of the folder of
/// another registry, or a file made aside at a freeze.
struct Visit {
    name: String,
    /// What the try of its lock found, once tried.
    locked: Option<LockTry>,
}

/// The lock of a file a harvest visits, for one run: taken (held while free again, `None`
/// otherwise), held by another, or a try that failed.
enum HarvestLock {
    Taken(Option<persist::StorageLock>),
    Held,
    Failed,
}

/// What a harvest found trying a lock, kept for the runs again of its step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LockTry {
    /// Taken: its registry is gone.
    Taken,
    /// Held by another: its registry lives.
    Held,
    /// The try failed: nothing is known; the next harvest tries again.
    Failed,
}

/// What a folder of checkpoints holds, read.
struct FolderContents {
    /// Whether it holds a checkpoint.
    points: bool,
    /// Its folders, its own last.
    folders: Vec<StoragePath>,
    /// Its files that are not checkpoints: the temporaries of writes cut halfway, and any
    /// other.
    others: Vec<StoragePath>,
}

impl FolderContents {
    /// Takes the files `names` of `folder`: `true`, and nothing more, once a checkpoint is
    /// among them.
    fn take_files(&mut self, folder: &StoragePath, names: Vec<String>) -> bool {
        for name in names {
            if name.ends_with(CHECKPOINT_SUFFIX) {
                self.points = true;
                return true;
            }
            if let Some(file) = folder.join(&name) {
                self.others.push(file);
            }
        }
        false
    }
}

/// What became of a folder of checkpoints its lock holder erases.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FolderErased {
    /// It holds a checkpoint: untouched.
    HoldsPoints,
    /// It holds a file of another kind: its lock file stays, for a later freeze.
    Kept,
    /// An erasing failed: its lock file stays, for the next harvest.
    Unfinished,
    /// Gone, its lock file last.
    Erased,
}

impl JobControl {
    /// The control of a job at its first step: from the stage `resumed_stage` and the state
    /// `resumed_state` of a point (0 and nothing for a new job), its arguments in JSON, its
    /// log of storage, and the invocation, the track and the scopes of its own envelope.
    fn fresh(
        id: JobId,
        envelope: &Envelope,
        resumed: (u32, Vec<u8>),
        args_json: Vec<u8>,
        storage: Box<StorageLog>,
    ) -> Self {
        Self {
            id,
            resumed_stage: resumed.0,
            resumed_state: resumed.1,
            args_json,
            storage,
            invocation: envelope.invocation,
            track: envelope.track,
            ending: false,
            state: None,
            sleeping: false,
            checkpoint: None,
            closing: None,
            grants: envelope.grants,
            answers_pending: false,
            checkpoint_born: None,
            housekeeping: None,
            point_durable: false,
            woken_while_clearing: false,
            stopped: false,
            #[cfg(feature = "federation")]
            federated: 0,
            #[cfg(feature = "federation")]
            handed: false,
            #[cfg(feature = "federation")]
            unchanged: false,
        }
    }

    pub(crate) fn is_cancelled(&self, registry: &Registry) -> bool {
        registry
            .jobs
            .slot(self.id)
            .is_some_and(|slot| slot.cancel.load(Ordering::Acquire))
    }

    pub(crate) fn is_paused(&self, registry: &Registry) -> bool {
        registry
            .jobs
            .slot(self.id)
            .is_some_and(|slot| slot.pause.load(Ordering::Acquire))
    }

    pub(crate) fn progress(&self, registry: &Registry, permille: u32, stage: u32) {
        if let Some(slot) = registry.jobs.slot(self.id) {
            slot.progress.store(permille, Ordering::Release);
            slot.stage.store(stage, Ordering::Release);
        }
        registry.job_event(
            false,
            self.id,
            self.invocation,
            self.track,
            [u64::from(permille), u64::from(stage)],
        );
    }

    pub(crate) fn resumed_stage(&self) -> u32 {
        self.resumed_stage
    }

    /// The bytes the checkpoint it resumes from kept (empty for a fresh job).
    pub(crate) fn resumed_state(&self) -> &[u8] {
        &self.resumed_state
    }
}

/// A job, as the scheduler runs it: the facade's runner calls `Registry::step_job` with it
/// until it is over.
pub struct JobTask {
    pub(crate) decl: &'static CommandDecl,
    pub(crate) envelope: Box<Envelope>,
    pub(crate) control: JobControl,
    pub(crate) priority: JobPriority,
}

impl JobTask {
    /// The job.
    pub fn id(&self) -> JobId {
        self.control.id
    }

    /// Its rank: the band of the scheduler it goes to. A `background` job goes to the
    /// background band and never takes the time of a frame.
    pub fn priority(&self) -> JobPriority {
        self.priority
    }

    /// The name of its command: that of a command a provider inscribed, for its job.
    pub fn command(&self) -> &'static str {
        #[cfg(feature = "federation")]
        if let Some(name) = self
            .control
            .federated
            .checked_sub(1)
            .and_then(t3dd_collections::NameId::from_raw)
        {
            return name.text();
        }
        self.decl.name
    }
}

/// Why a job is kept aside (`Registry::park`): what its keeping reads again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Parking {
    /// Paused: a resume or a cancel takes it up.
    Pause,
    /// Asleep until a wake: a wake or a cancel takes it up.
    Sleep,
    /// Waiting on its storage, or for room for its end: a wake takes it up.
    Wait,
}

/// What one step of a job gives back to the runner.
pub enum JobPoll {
    /// More to do: take it again.
    Continue(JobTask),
    /// Over: its envelope is delivered.
    Done,
    /// Paused: kept by the registry until resumed.
    Parked,
}

/// Provided by the facade over the scheduler (`JobRunner` of the scheduler's design).
///
/// A runner held behind an `Arc` is a runner too: the relay below gives each method to the
/// runner it holds. A method added here with a body by default enters that relay as well;
/// otherwise the relay would answer the default in place of the runner it holds.
pub trait BackgroundRunner: Send + Sync {
    /// Runs `job` on the band of its priority; the job comes back to
    /// `Registry::step_job` until it is over. Refused, the job comes back with the reason.
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>>;

    /// `job` was cancelled (`Registry::cancel_job`), once its cancel is written: a runner
    /// that holds a job aside on its own (paused for energy) gives it its next step, which
    /// sees the cancel and ends it. Called once per cancel that succeeds of a job the runner
    /// holds, never for a job unknown or over, nor for a job the registry kept aside (it gave
    /// its place back, and the registry takes it up itself). Possibly on a frame, through a
    /// system's `job.cancel` (a command of control, played at once): one bounded walk of the
    /// places, without a lock. Nothing by default.
    fn cancelled(&self, _job: JobId) {}

    /// The handler of a job panicked on this thread: the registry caught the panic, wrote it
    /// to the journal and answers the call itself (`Registry::step_job`). What the runner
    /// keeps of that panic on this thread goes. Called on the thread of the panic, once per
    /// panic, never on the way of a step that does not panic. Nothing by default.
    fn handler_panicked(&self) {}

    /// Whether `error`, a refusal of this runner, says that it stops (the engine stopping):
    /// the job refused then ends as a cancel does and keeps every point it could resume from
    /// (`Registry::close_refused`). Read from the code of the refusal, never from a state of
    /// the runner read later. `false` by default.
    fn refused_for_stop(&self, _error: &CommandError) -> bool {
        false
    }
}

/// A runner shared by its holders (a registry and its test): each method given to the runner
/// held, those with a body by default too.
impl<T: BackgroundRunner + ?Sized> BackgroundRunner for std::sync::Arc<T> {
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>> {
        (**self).spawn(job)
    }

    fn cancelled(&self, job: JobId) {
        (**self).cancelled(job);
    }

    fn handler_panicked(&self) {
        (**self).handler_panicked();
    }

    fn refused_for_stop(&self, error: &CommandError) -> bool {
        (**self).refused_for_stop(error)
    }
}

/// A job the runner refused, given back with the reason.
pub struct SpawnRefused {
    /// The job.
    pub task: JobTask,
    /// Why.
    pub error: CommandError,
}

/// A wait of a caller, served by its endpoint without blocking a thread.
#[derive(Debug)]
pub struct Waiting {
    /// The call that waits.
    pub invocation: InvocationId,
    /// When it answers anyway, on the monotonic clock of the registry.
    pub deadline_ns: u64,
    /// What it waits for.
    pub on: WaitOn,
    /// A wait of events, of an end or on topics counts itself among the waits on each of its
    /// topics while it lives, for the sorter of the events (`Registry::sort_events`): given back
    /// when it goes, however it goes (answered, dropped, its source ended or dropped).
    counted: Option<WaitCounts>,
    /// Such a wait also counts itself among the readers of its topics, the
    /// count `emit` reads: given back when it goes, however it goes.
    readers: Option<std::sync::Arc<[AtomicU32]>>,
    /// A wait of an end owes its module the word that it ended, when it goes, however it goes.
    ending: Option<EndingHold>,
}

/// What a wait of an end holds while it lives: the list where it says that it ended.
#[derive(Debug)]
struct EndingHold {
    owed: std::sync::Arc<EndingsOwed>,
    /// Whether its end, owed as it goes, wakes the service: yes when it goes without the
    /// registry at hand (`CallSource::drop_wait`, a source dropped without `end_source`); no
    /// when the registry lets it go and tells its module at once (`Waiting::let_go`).
    wakes: bool,
}

impl Waiting {
    /// The wait of `invocation` until `deadline_ns` on `on`. One of events is counted among the
    /// readers of its topics on `registry`, then among the waits of the sorter: an event nobody
    /// reads is never written, so a wait that is no reader would sleep through the event it waits
    /// for when no one subscribed to its topic.
    fn new(registry: &Registry, invocation: InvocationId, deadline_ns: u64, on: WaitOn) -> Self {
        let (counted, readers) = match &on {
            WaitOn::Events { topics, .. } => {
                let (counted, readers) = Self::count_on(registry, topics);
                (Some(counted), Some(readers))
            }
            WaitOn::Job { .. }
            | WaitOn::Prepared(_)
            | WaitOn::Ending(_)
            | WaitOn::Held
            | WaitOn::Topics(_) => (None, None),
        };
        Self {
            invocation,
            deadline_ns,
            on,
            counted,
            readers,
            ending: None,
        }
    }

    /// Counts a wait among the readers of `topics` on `registry`, then among the waits of the
    /// sorter: what the wait holds, to give both counts back as it goes.
    fn count_on(
        registry: &Registry,
        topics: &[crate::events::TopicId],
    ) -> (WaitCounts, std::sync::Arc<[AtomicU32]>) {
        registry.count_topic_reader(topics);
        (
            WaitCounts::enter(&registry.events.waited, topics),
            std::sync::Arc::clone(&registry.events.readers),
        )
    }

    /// The wait of `invocation` on topics, `wait`, until `deadline_ns`, registered on `registry`
    /// in the one order of its inscription (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3):
    /// counted among the readers of its topics, then among the waits of the sorter; the level
    /// of the sorter it looked up to is read after (`TopicsWait::looked`). The condition is
    /// judged by the caller, after.
    fn topics(
        registry: &Registry,
        invocation: InvocationId,
        deadline_ns: u64,
        mut wait: TopicsWait,
    ) -> Self {
        let (counted, readers) = Self::count_on(registry, &wait.topics);
        wait.looked = registry.events_level_in_order();
        Self {
            invocation,
            deadline_ns,
            on: WaitOn::Topics(wait),
            counted: Some(counted),
            readers: Some(readers),
            ending: None,
        }
    }

    /// The wait of the end `wait` until `deadline_ns`, registered on `registry` in the order of
    /// its side of the protocol (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3): counted
    /// among the waits of the sorter and among the readers of its topics, then the fence; the
    /// level it looked up to is read after (`EndingWait::looked`), and only then the outcome.
    fn ending(registry: &Registry, deadline_ns: u64, mut wait: EndingWait) -> Self {
        let counted = WaitCounts::enter(&registry.events.waited, wait.topics());
        registry.count_ending_reader(wait.topics());
        wait.looked = registry.events_level();
        Self {
            invocation: wait.ending.invocation,
            deadline_ns,
            on: WaitOn::Ending(wait),
            counted: Some(counted),
            readers: Some(std::sync::Arc::clone(&registry.events.readers)),
            ending: Some(EndingHold {
                owed: std::sync::Arc::clone(&registry.endings_owed),
                wakes: true,
            }),
        }
    }
}

impl Waiting {
    /// The registry lets this wait go and tells its module at once (`end_owed_endings`): its end,
    /// owed as it goes, wakes no service.
    pub(crate) fn let_go(&mut self) {
        if let Some(hold) = &mut self.ending {
            hold.wakes = false;
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let topics: &[crate::events::TopicId] = match &self.on {
            WaitOn::Events { topics, .. } => topics,
            WaitOn::Ending(wait) => wait.topics(),
            WaitOn::Topics(wait) => &wait.topics,
            WaitOn::Job { .. } | WaitOn::Prepared(_) | WaitOn::Held => &[],
        };
        if let Some(counted) = &self.counted {
            counted.leave(topics);
        }
        if let Some(readers) = &self.readers {
            for topic in topics {
                if let Some(count) = readers.get(usize::from(topic.0)) {
                    crate::events::release_count(count);
                }
            }
        }
        if let (Some(hold), WaitOn::Ending(wait)) = (&self.ending, &self.on)
            && let Some(ending) = wait.decl.ending
        {
            hold.owed.owe(ending, wait.ending, hold.wakes);
        }
    }
}

/// The waits of an end gone whose module is still to be told (`EndingAnswer::ended`): a wait
/// goes wherever its source drops it (`CallSource::drop_wait`, a source dropped without
/// `end_source`), the registry not at hand. An end owed is work of node S2: it wakes the
/// service as any work of node S2 does, and the next pass tells each module, before it reads
/// its lists. The service of the waits, the end of a source and the gate tell them too, whichever
/// comes first: never later than the next pass of node S2 of a host whose service is woken.
pub(crate) struct EndingsOwed {
    /// How many wait in `owed`: the registry takes its lock only then.
    count: core::sync::atomic::AtomicUsize,
    owed: std::sync::Mutex<Vec<(&'static crate::decl::EndingDecl, crate::decl::Ending)>>,
    /// The list the registry exchanges with `owed` to tell the modules, kept with its places
    /// from one turn to the next: told out of every lock.
    spare: std::sync::Mutex<Vec<(&'static crate::decl::EndingDecl, crate::decl::Ending)>>,
    /// The waker of the service and its mark of the work of node S2, those of the registry.
    waker: std::sync::Arc<std::sync::OnceLock<Box<dyn crate::registry::ServiceWaker>>>,
    asked: std::sync::Arc<AtomicBool>,
}

impl core::fmt::Debug for EndingsOwed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EndingsOwed")
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

impl EndingsOwed {
    /// The list of a registry whose service `waker` wakes through the mark `asked`.
    pub(crate) fn new(
        waker: std::sync::Arc<std::sync::OnceLock<Box<dyn crate::registry::ServiceWaker>>>,
        asked: std::sync::Arc<AtomicBool>,
    ) -> Self {
        Self {
            count: core::sync::atomic::AtomicUsize::new(0),
            owed: std::sync::Mutex::new(Vec::new()),
            spare: std::sync::Mutex::new(Vec::new()),
            waker,
            asked,
        }
    }

    /// The wait of `ending` ended: its module is owed the word, and, when `wake`, the service is
    /// woken for it (the wait went without the registry at hand).
    fn owe(&self, decl: &'static crate::decl::EndingDecl, ending: crate::decl::Ending, wake: bool) {
        {
            let mut owed = self.owed.locked();
            owed.push((decl, ending));
            self.count.fetch_add(1, Ordering::Release);
        }
        if wake {
            crate::registry::wake_by_mark(&self.waker, &self.asked);
        }
    }

    /// Whether an end is owed: one atomic read.
    pub(crate) fn owes(&self) -> bool {
        self.count.load(Ordering::Acquire) > 0
    }
}

/// The wait of the end of a call whose end is an event (`WaitOn::Ending`).
#[derive(Clone, Debug)]
pub struct EndingWait {
    /// The command, for the envelope of its answer.
    pub(crate) command: crate::decl::CommandId,
    /// Its declaration: its result, its `ending`.
    pub(crate) decl: &'static CommandDecl,
    /// What its handler noted.
    pub(crate) ending: crate::decl::Ending,
    /// The track of the call: its answer of end is of the same track as its `pending`.
    pub(crate) track: TrackId,
    /// The topics of its end, `done` then `failed` when it has one.
    topics: [crate::events::TopicId; crate::events::ENDING_TOPICS],
    /// How many of `topics` it reads.
    topic_count: usize,
    /// How far it looked, finding nothing of its end: the level of the sorter at its
    /// registration, then where its last read went up to. Only what the sorter numbers past it
    /// can be its end.
    pub(crate) looked: u64,
}

impl EndingWait {
    /// The wait of `ending`, of the command `command` of `decl` called on `track`, on `topics`.
    pub(crate) fn new(
        (command, decl, track): (crate::decl::CommandId, &'static CommandDecl, TrackId),
        ending: crate::decl::Ending,
        topics: crate::registry::EndingTopics,
    ) -> Self {
        let failed = topics.failed;
        Self {
            command,
            decl,
            ending,
            track,
            topics: [topics.done, failed.unwrap_or(topics.done)],
            // `done`, and `failed` when it has one.
            topic_count: 1 + usize::from(failed.is_some()),
            looked: 0,
        }
    }

    /// The topics it reads.
    pub(crate) fn topics(&self) -> &[crate::events::TopicId] {
        self.topics.get(..self.topic_count).unwrap_or(&self.topics)
    }

    /// Whether `event` ends this wait: it carries its invocation and its subject.
    fn is_its_end(&self, event: &crate::events::EventRecord) -> bool {
        let invocation = self.ending.invocation;
        event.invocation == (invocation.source.to_word(), invocation.seq)
            && event.payload[0] == self.ending.subject
    }
}

impl PartialEq for EndingWait {
    /// One wait per call.
    fn eq(&self, other: &Self) -> bool {
        self.ending.invocation == other.ending.invocation
    }
}

impl Eq for EndingWait {}

/// A wait on topics with a condition of its module (`WaitOn::Topics`): its topics, copied at its
/// inscription, the arguments and the condition, how far it looked and what it lost.
#[derive(Clone)]
pub struct TopicsWait {
    /// The topics whose events the condition judges.
    pub(crate) topics: Vec<crate::events::TopicId>,
    /// The arguments of the condition.
    args: crate::events::TopicWaitWords,
    /// The condition.
    condition: &'static dyn crate::events::TopicCondition,
    /// The track of the call: its answer is of the same track.
    track: TrackId,
    /// The result the command declares: the answer of the condition is copied into a value of
    /// it, as the answer given at once is.
    result: &'static t3dd_reflect::TypeDesc,
    /// How far it looked: the level of the sorter read at its inscription, then where its last
    /// read went up to. Only what the sorter numbers past it is new to it.
    pub(crate) looked: u64,
    /// The events of its topics lost while it waited, told by the reads.
    lost: u64,
}

impl core::fmt::Debug for TopicsWait {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TopicsWait")
            .field("topics", &self.topics)
            .field("args", &self.args)
            .field("track", &self.track)
            .field("looked", &self.looked)
            .field("lost", &self.lost)
            .finish_non_exhaustive()
    }
}

impl PartialEq for TopicsWait {
    /// The same topics, arguments, track and reads, of the same condition.
    fn eq(&self, other: &Self) -> bool {
        self.topics == other.topics
            && self.args == other.args
            && self.track == other.track
            && self.looked == other.looked
            && self.lost == other.lost
            && core::ptr::eq(self.result, other.result)
            && core::ptr::addr_eq(self.condition, other.condition)
    }
}

impl Eq for TopicsWait {}

/// What the gate does with a call whose end is an event, once its handler noted it.
pub(crate) enum EndingStart {
    /// The outcome was written already: the final answer, and its result.
    Answered(crate::decl::HandlerResult, Option<Box<dyn Reflect>>),
    /// A wait of its source holds the call: `pending`, an answer to follow.
    Waits,
    /// Nothing waits: `pending`, which names the command that reads the outcome again.
    Pending(&'static str),
}

/// The counts of the waits of events on each topic of a registry, by rank, as a wait of events
/// holds them.
#[derive(Debug)]
struct WaitCounts(std::sync::Arc<[AtomicU32]>);

impl WaitCounts {
    /// A wait on `topics` counts itself among `counts`: in the one order of the level of the
    /// sorter, so that either the sorter sees it or it sees what the sorter numbered.
    fn enter(counts: &std::sync::Arc<[AtomicU32]>, topics: &[crate::events::TopicId]) -> Self {
        for topic in topics {
            if let Some(count) = counts.get(usize::from(topic.0)) {
                count.fetch_add(1, Ordering::SeqCst);
            }
        }
        Self(std::sync::Arc::clone(counts))
    }

    /// The wait on `topics` goes.
    fn leave(&self, topics: &[crate::events::TopicId]) {
        for topic in topics {
            if let Some(count) = self.0.get(usize::from(topic.0)) {
                count.fetch_sub(1, Ordering::SeqCst);
            }
        }
    }
}

/// What a call waits for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WaitOn {
    /// A job. `report`: `job.wait`, answered by the report of the job when it ends or at
    /// the deadline. Otherwise the call that started the job: its final envelope is the
    /// answer when the job ends in time, its `pending` at the deadline.
    Job {
        /// The job.
        job: JobId,
        /// Whether the answer is the report.
        report: bool,
    },
    /// Events after a number (`event.read` with `wait_ms`), answered by a page as soon as
    /// one comes, or an empty page at the deadline.
    Events {
        /// The topics.
        topics: Vec<crate::events::TopicId>,
        /// The number to read after.
        after: u64,
        /// The events at most.
        limit: usize,
        /// How far the wait looked, finding nothing for its topics: the greater of `after` and
        /// the level of the sorter its last read went up to. Only what the sorter numbers past
        /// it can be new to the wait: a service skips the wait until the level passes it, and
        /// reads from it.
        looked: u64,
    },
    /// A prepared command, on its invocation: no job is known until node S2 starts it, in
    /// the order of arrival. Its final envelope is the answer when it comes in time; at the
    /// deadline, `pending`, with the job once it started, without one before.
    Prepared(PreparedWait),
    /// The end of a request a command deposited, its end an event (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
    /// §3.7.3): answered from the outcome its module wrote, found at the
    /// registration, at an event of its end, after a gap, or at the deadline; `pending`
    /// otherwise, which names the command that reads the outcome again.
    Ending(EndingWait),
    /// The end of a call whose `pending`, marked that its answer follows, came by the boundary
    /// of its track, held by the host that serves it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): its end comes through the outbound queue as any envelope; this wait only says
    /// its deadline, at which it answers `pending`, unmarked, and leaves.
    Held,
    /// A condition of a module on its topics (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1 and §3.7.3): answered as soon as an event of its topics meets it, or as it
    /// holds on the state after a gap, or at the deadline with what it reads, never a failure.
    Topics(TopicsWait),
}

impl WaitOn {
    /// Whether the answer of end of its call comes from a service of the waits alone (events,
    /// the report of a job, an end): dropped, nothing answers its call any more. A job started
    /// or a prepared call answers through the outbound queue all the same.
    pub(crate) fn answers_its_end(&self) -> bool {
        matches!(
            self,
            Self::Events { .. }
                | Self::Job { report: true, .. }
                | Self::Ending(_)
                | Self::Topics(_)
        )
    }
}

/// Fixed (structure): the word of a source that has no wait, above every deadline.
const NO_WAIT: u64 = u64::MAX;

/// The nearest deadline of the waits of a source, read by its endpoint without the lock that
/// holds the source (`CallSource::nearest_wait`): one atomic word, shared by the source and
/// whoever asked for it. Written with the source held: lowered when a wait is registered, set
/// again by each service of its waits. Never later than the nearest deadline; earlier only
/// after the waits of a source left without a service (the end of the source),
/// which the next service corrects: read early, it costs one round of the endpoint, never a
/// wait answered late.
#[derive(Clone, Debug)]
pub struct NearestWait(std::sync::Arc<AtomicU64>);

impl NearestWait {
    /// The word of `waits`, made now.
    pub(crate) fn of(waits: &[Waiting]) -> Self {
        Self(std::sync::Arc::new(AtomicU64::new(nearest_of(waits))))
    }

    /// The nearest deadline is that of `waits`: a service of the waits, or a wait dropped.
    pub(crate) fn set(&self, waits: &[Waiting]) {
        self.0.store(nearest_of(waits), Ordering::Release);
    }

    /// A wait of `deadline_ns` was registered: whether it brought the nearest deadline earlier,
    /// read from the word the exchange gives back.
    fn lower(&self, deadline_ns: u64) -> bool {
        self.0.fetch_min(deadline_ns, Ordering::Release) > deadline_ns
    }

    /// The time from now until the nearest deadline of the waits of its source, on the clock of
    /// `registry`, zero once it passed; `None` when the source has no wait. One atomic read,
    /// and a read of the clock only when a wait is there.
    pub fn time_left(&self, registry: &Registry) -> Option<core::time::Duration> {
        let deadline = self.0.load(Ordering::Acquire);
        (deadline != NO_WAIT).then(|| {
            core::time::Duration::from_nanos(deadline.saturating_sub(registry.clock.now().0))
        })
    }
}

/// The nearest deadline of `waits`, [`NO_WAIT`] when there is none.
fn nearest_of(waits: &[Waiting]) -> u64 {
    waits
        .iter()
        .map(|waiting| waiting.deadline_ns)
        .min()
        .unwrap_or(NO_WAIT)
}

/// What node S2 and the caller waiting for a prepared command tell each other, without a
/// lock: one word, so that the deadline, the start of the job and the end of the call are
/// each decided once, in one order. The start and the deadline change it by compare-and-swap;
/// the end of the call writes it directly, a final state that wins over every other. Shared
/// by the call and the wait only: the last of the two to let go frees it, the call's end at
/// node S2 included.
#[derive(Clone, Debug)]
pub struct PreparedWait(std::sync::Arc<PreparedWaitWord>);

/// The word of a wait on a prepared command: `WAIT_PENDING`, `WAIT_ANSWERED`, `WAIT_OVER`,
/// or the wake word of its job (its handle's word, `RawHandle::to_word`), which is never one of
/// those (its generation, in the high half, is never 0).
#[derive(Debug, Default)]
struct PreparedWaitWord(AtomicU64);

/// Writes the answer of a condition of a wait on topics, `answer`, into the result of its call,
/// `out`: `done`. An answer of another type than the result the command declares is a defect of
/// its module: `command.internal`.
fn write_topic_answer(
    out: &mut dyn Reflect,
    answer: &dyn Reflect,
) -> Result<crate::decl::Applied, CommandError> {
    t3dd_reflect::copy_value(out, answer).map_err(|_| crate::gate::internal())?;
    Ok(crate::decl::Applied::Done)
}

/// Fixed (structure): no job started, the deadline not passed: the word a wait starts at.
const WAIT_PENDING: u64 = 0;
/// Fixed (structure): the deadline was answered by `pending`: the caller waits no more.
const WAIT_ANSWERED: u64 = 1;
/// Fixed (structure): the call ended: its final envelope goes out.
const WAIT_OVER: u64 = 2;

/// What the deadline of a wait on a prepared command answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AtDeadline {
    /// `pending`, with the job once one started.
    Pending(Option<JobId>),
    /// Nothing: the call ended, its final envelope is the answer.
    Nothing,
}

impl PartialEq for PreparedWait {
    /// One wait is itself only.
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PreparedWait {}

impl PreparedWait {
    /// A wait whose job has not started.
    pub(crate) fn new() -> Self {
        Self(std::sync::Arc::default())
    }

    /// Its job starts, before it can run: `true` when the caller still waits (it follows the
    /// job from now); `false` when its deadline was answered already, without the job (the
    /// caller is then told the job by a second `pending`, out before the job runs).
    pub(crate) fn started(&self, job: JobId) -> bool {
        self.0
            .0
            .compare_exchange(
                WAIT_PENDING,
                job.raw().to_word(),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    /// The call ended; its final envelope goes out after this. A deadline not answered by
    /// now is never answered.
    pub(crate) fn finished(&self) {
        self.0.0.store(WAIT_OVER, Ordering::Release);
    }

    /// Whether the caller still waits on the call: its final envelope has not gone out, and
    /// its deadline was not answered. A job over whose end is still to be applied is waited
    /// for still: at the deadline, its `pending` says the job.
    fn waits(&self) -> bool {
        !matches!(self.0.0.load(Ordering::Acquire), WAIT_ANSWERED | WAIT_OVER)
    }

    /// The deadline passed: decided once, against the start of the job and the end of the
    /// call, so that no `pending` ever follows the final answer.
    pub(crate) fn at_deadline(&self) -> AtDeadline {
        let mut word = self.0.0.load(Ordering::Acquire);
        loop {
            if word == WAIT_ANSWERED || word == WAIT_OVER {
                return AtDeadline::Nothing;
            }
            match self.0.0.compare_exchange_weak(
                word,
                WAIT_ANSWERED,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) if word == WAIT_PENDING => return AtDeadline::Pending(None),
                Ok(_) => {
                    return AtDeadline::Pending(RawHandle::from_word(word).map(JobId::from_raw));
                }
                Err(now) => word = now,
            }
        }
    }
}

/// What `job.status` reads of a job.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JobInfo {
    /// The state.
    pub state: JobState,
    /// The progress, in thousandths.
    pub progress: u32,
    /// The stage.
    pub stage: u32,
    /// The command, by rank.
    pub command: u32,
}

// The life of a checkpoint (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md §3.4, §3.7.1). The
// checkpoints of a registry belong to it: written in its own folder,
// `<token>/<command>/<birth>-<job>.ckpt` under the root of checkpoints, under the lock of
// `<token>.lock`, created already held at its freeze (made aside, locked, renamed) and held
// for its life. Within it, the table of jobs is the one authority; between registries,
// only that lock, taken and kept, never looked at then taken.
//
// | state             | on the disk                      | who moves it on                              | a death leaves                     |
// |-------------------|----------------------------------|----------------------------------------------|------------------------------------|
// | (freeze)          | `<token>.lock`, held             | the registry, at its freeze; then it         | its lock file, free; or, cut while |
// |                   |                                  | harvests the free lock files of folders with | made aside, a free `.new`: both    |
// |                   |                                  | no checkpoint and the free `.new` (read      | harvested by the next freeze or    |
// |                   |                                  | first without the lock; taken only when no   | housekeeping of any registry       |
// |                   |                                  | checkpoint is seen, read again, temporaries, |                                    |
// |                   |                                  | folders and lock file erased while held,     |                                    |
// |                   |                                  | given back)                                  |                                    |
// | written           | `.ckpt`, the folder held         | its job, at each checkpoint (no copy kept)   | the point, resumable               |
// | left              | the same, its job over           | its job, cancelled: keeps it to resume       | the point, resumable               |
// | resuming          | the same, marked in the table    | a resume, in the job of its call: adopts the | the point, resumable               |
// |                   |                                  | folder if it must and marks the point in one |                                    |
// |                   |                                  | hold of the table (one at a time), reads it; |                                    |
// |                   |                                  | the job becomes the job resumed, in its one  |                                    |
// |                   |                                  | place; refused or failed before, the mark    |                                    |
// |                   |                                  | goes, the file never moved                   |                                    |
// | kept              | the same, while the job resumed  | the job resumed: keeps it, marked, until its | the point, resumable               |
// |                   | writes no point of its own       | command writes its first point of its own;   |                                    |
// |                   |                                  | cancelled meanwhile, the mark goes, the file |                                    |
// |                   |                                  | never moved                                  |                                    |
// | erased            | nothing                          | its job at its last step, by its log, before | the point                          |
// |                   |                                  | its end is posted; the job resumed, in a     |                                    |
// |                   |                                  | pass of its own once its command wrote its   |                                    |
// |                   |                                  | first point of its own, or at its end (a     |                                    |
// |                   |                                  | cancel while the erasing waits on the        |                                    |
// |                   |                                  | storage erases it too); the housekeeping of  |                                    |
// |                   |                                  | its folder (chosen and marked under the      |                                    |
// |                   |                                  | table's lock, erased, its mark given back)   |                                    |
// | resumed, not      | the point, marked for the life   | nobody: the job resumed that could not erase | two points for one job: the old,   |
// | erasable          | of the registry                  | it keeps it marked, `io_failed` said         | and the one the resumed job wrote; |
// |                   |                                  |                                              | the next resume takes either as a  |
// |                   |                                  |                                              | point of its own, the job runs     |
// |                   |                                  |                                              | again from it                      |
// | left by a death   | `.ckpt`, the folder's lock free  | a resume of another registry, which adopts   | —                                  |
// | adopted           | the same, its lock held by the   | the job of the resume that adopted it: once  | the folder, free again             |
// |                   | registry that resumes from it    | the old point erased, gives the lock back,   |                                    |
// |                   |                                  | when nothing of it is marked, the folder     |                                    |
// |                   |                                  | erased first, its lock file while held, when |                                    |
// |                   |                                  | it holds no checkpoint at all                |                                    |
// | (end)             | nothing, when its folder holds   | the registry as it ends: its folder erased,  | its lock file, free: harvested     |
// |                   | no checkpoint                    | its lock file while held, then its lock      | later                              |
// |                   |                                  | given back                                   |                                    |
//
// The old point of a job resumed stays until its command writes its first point of its own
// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1): new written, then old erased, in a pass of its own. A cancel or a death
// before leaves the old point alone, resumable: no work is lost. Between the first new point
// and the erasing, the job holds two points, the old one marked: the housekeeping of a
// folder never chooses nor counts a point a resume holds, nor a point that could not be
// erased, so its bound `job.checkpoint_kept` is passed by one for that time only, plus the
// points that could not be erased, and a death then leaves both, resumable after a relaunch: a
// resume of either runs the job again from that point; the other stays until resumed or
// erased by the housekeeping of its folder. So does a point that cannot be erased, marked
// for the life of the registry.
// `job.list {resumable: true}` only reads: the points of its own folder and of the folders
// whose lock is free, none adopted, nothing erased; a point gone meanwhile is skipped. A
// folder whose lock is held is never read nor touched.
//
// A harvest reads a folder before it takes its lock: a registry retains for its life the
// folders it saw holding checkpoints, kept for a file of another kind, or with their lock
// held (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1), and its housekeeping never visits them again (the next freeze does);
// a try of a lock or an erasing that fails is not retained, the next harvest tries again.
// No harvest lock is held across a wait on the storage or a pause of a job: a lock taken
// once proves its registry gone, and nothing writes in its folder after.
//
// The giving back of an adopted folder that waits on the storage belongs to the call that
// gives it back (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1): no other call takes its lock meanwhile; a call that ends
// otherwise during the wait gives the folder back as it ends. A point is written without a
// kept copy, a record or a reading of the previous one (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1): cut, it leaves the
// new point, or the old one and an orphan temporary its next write takes away.

/// The format of a checkpoint.
const CHECKPOINT_FORMAT: &str = "t3dd.job-checkpoint.v1";

/// The suffix of a checkpoint.
const CHECKPOINT_SUFFIX: &str = ".ckpt";

/// The suffix of the file the folder of a registry is locked by, next to the folder.
const FOLDER_LOCK_SUFFIX: &str = ".lock";

/// The suffix of a lock file made aside at a freeze, before it is renamed onto its name.
const FOLDER_ASIDE_SUFFIX: &str = ".new";

/// The file the folder of checkpoints `token` is locked by.
fn folder_lock_path(token: &str) -> Result<StoragePath, CommandError> {
    let name = format!("{token}{FOLDER_LOCK_SUFFIX}");
    StoragePath::new(StorageRoot::Checkpoint, &name)
        .ok_or_else(|| built(codes::INVALID_ARGUMENTS, name))
}

/// Fixed (format): the hexadecimal digits of the token of a folder of checkpoints, a number
/// of 128 bits written whole: the width of every token (`persist::TOKEN_DIGITS`).
pub(crate) const FOLDER_TOKEN_DIGITS: usize = crate::persist::TOKEN_DIGITS;

/// Fixed (format): the hexadecimal digits of a word of 64 bits written whole (the fingerprint
/// of the project in the header of a checkpoint, the birth in its name): read by the writing
/// and by the comparison.
const WORD_DIGITS: usize = 2 * size_of::<u64>();

/// Fixed (format): what ends the header of a checkpoint, before its state: the end of its
/// last line, then an empty line.
const CHECKPOINT_HEADER_END: &str = "\n\n";

/// Whether `token` is the token of a folder: `FOLDER_TOKEN_DIGITS` hexadecimal digits.
fn is_folder_token(token: &str) -> bool {
    token.len() == FOLDER_TOKEN_DIGITS && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The number a token of a folder writes: `None` when it is not one.
fn token_number(token: &str) -> Option<u128> {
    if !is_folder_token(token) {
        return None;
    }
    u128::from_str_radix(token, 16).ok()
}

/// The token of the folder a checkpoint is in: the first part of its path.
pub(crate) fn folder_token(path: &StoragePath) -> String {
    path.relative
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The job a name of checkpoint (`<birth>-<job>.ckpt`) belongs to.
fn checkpoint_job(name: &str) -> Option<JobId> {
    let (_, job) = name.split_once('-')?;
    JobId::parse(job.strip_suffix(CHECKPOINT_SUFFIX)?).ok()
}

mod place {
    use crate::ids::JobId;

    /// The place of a job taken before it starts, hidden until then: started once or given
    /// back once, never copied, never made again from its handle.
    #[must_use = "a place reserved is started or given back"]
    #[derive(PartialEq, Eq, Debug)]
    pub(crate) struct ReservedPlace {
        id: JobId,
    }

    impl ReservedPlace {
        /// The place `id`, reserved by the table.
        pub(super) fn reserved(id: JobId) -> Self {
            Self { id }
        }

        /// The handle the job will have.
        pub(crate) fn id(&self) -> JobId {
            self.id
        }
    }
}
pub(crate) use place::ReservedPlace;

/// A job readied in its place, not started: started once (`launch_ready`), or its place
/// given back.
#[must_use = "a job readied is started or given back"]
struct ReadyJob {
    place: ReservedPlace,
    task: JobTask,
}

/// The job of a call gone on as a job at a boundary, at node 1, node 2 or node S2, visible
/// (`running` for `job.status` and `job.wait`) and not spawned: carried by its `pending`
/// (`Envelope::launch`), it is spawned once that `pending` enters a queue out
/// (`Registry::launch_continued`). Let go before, with the table its `pending` waited in (a
/// track dropped, a host that stops), it is closed all the same: it goes to the table of
/// refusals of its registry, raises the mark of the global work and wakes the service, so that
/// the next pass of node S2 ends it (`close_refused`), never left `running`.
#[must_use = "a job readied is spawned after its pending is out"]
pub(crate) struct ContinuedJob {
    /// The job; taken by its spawn.
    task: Option<JobTask>,
    /// The table of refusals of its registry.
    refused: std::sync::Arc<BoundedQueue<Box<SpawnRefused>>>,
    /// The mark of the global work of its registry.
    global_wake_asked: std::sync::Arc<core::sync::atomic::AtomicBool>,
    /// The wake of the service of its registry, once its host set one.
    service_waker: std::sync::Arc<std::sync::OnceLock<Box<dyn crate::registry::ServiceWaker>>>,
}

impl Drop for ContinuedJob {
    fn drop(&mut self) {
        let Some(task) = self.task.take() else {
            return;
        };
        let refused = Box::new(SpawnRefused {
            task,
            error: CommandError::new(
                codes::CANCELLED,
                t3dd_base::message!(
                    "the answer of the call was let go before it went out: its job never ran"
                ),
            ),
        });
        // A place per job: never full. The mark raised, the conductor runs the pass that ends
        // it (`global_work` sees the table); a loop asleep is woken by the service's wake.
        if self.refused.push(refused).is_ok()
            && crate::registry::raise_mark(&*self.global_wake_asked)
            && let Some(waker) = self.service_waker.get()
        {
            waker.wake();
        }
    }
}

/// The job of a prepared command readied at node S2, visible and not spawned: it is spawned
/// once its `pending`, when one goes, is in the outbound queue (`Registry::launch_prepared`);
/// given back only when it can wait nowhere (`Registry::unready_prepared`).
#[must_use = "a prepared job readied is spawned or given back"]
pub(crate) struct ReadyPrepared(JobTask);

impl ReadyPrepared {
    /// The job.
    pub(crate) fn job(&self) -> JobId {
        self.0.control.id
    }

    /// Its command.
    pub(crate) fn decl(&self) -> &'static CommandDecl {
        self.0.decl
    }

    /// Decides, once, whether the caller waiting on its invocation follows the job from now,
    /// before it can run: then no `pending` goes out. `false` with no caller waiting, or with
    /// its deadline answered already without the job: its `pending`, with the job, goes out
    /// first. It changes the word of the wait: called once per job, a second call would
    /// answer `false`.
    pub(crate) fn decide_followed(&self) -> bool {
        let id = self.job();
        self.0
            .envelope
            .prepared
            .as_ref()
            .and_then(|prepared| prepared.wait.as_ref())
            .is_some_and(|wait| wait.started(id))
    }
}

/// A prepared job readied whose `pending` waits for room in the outbound queue: kept as it
/// is, nothing made again, until node S2 finds room (`Registry::held_starts`).
pub(crate) struct HeldStart {
    /// Its `pending`, naming the job.
    pub(crate) pending: Box<Envelope>,
    /// The job, visible, its place counted among the running.
    pub(crate) ready: ReadyPrepared,
}

/// What the job of a prepared command took of its call comes back to it.
fn take_back(envelope: &mut Envelope, mut back: Box<Envelope>) {
    envelope.args = back.args.take();
    envelope.result = back.result.take();
    envelope.prepared = back.prepared.take();
    envelope.job = None;
}

/// The folders of checkpoints of a registry: its own, and those of registries gone that a
/// resume adopts for its time. Touched by jobs and callers, never by a frame.
pub(crate) struct CheckpointFolders {
    /// The lock of its own folder, created held at its freeze; `None` when the storage
    /// could not make it (its checkpoints are then refused).
    own: Option<persist::StorageLock>,
    /// The folders its resumes adopted, each with its lock, given back once nothing in it
    /// is resumed by this registry.
    adopted: Vec<Adopted>,
    /// The checkpoints a resume or the housekeeping of this registry holds: one at a time.
    resuming: Vec<StoragePath>,
    /// The checkpoints resumed that could not be erased: marked for the life of the
    /// registry, never resumed again by it.
    unerased: Vec<StoragePath>,
    /// The folders of other registries its housekeeping visits no more, by token, sorted:
    /// seen holding checkpoints, kept (a file of another kind), or their lock found held
    /// (their registry lives). For its life; the next freeze sees them again.
    retained: Vec<u128>,
    /// For the tests: called by a claim between the adoption of a folder and the mark of
    /// its point, the table held.
    #[cfg(test)]
    pub(crate) between_adoption_and_mark: Option<ClaimHook>,
}

/// A folder of another registry a resume adopted.
struct Adopted {
    token: String,
    /// `None` while a call that gives the folder back holds it (`Leaving`): the folder stays
    /// adopted meanwhile, and a claim of one of its points is marked as at any other moment,
    /// never refused `busy` by the lock this registry itself holds.
    lock: Option<persist::StorageLock>,
    /// Its giving back waits on the storage: only the call that gives it back takes it
    /// again, and runs the same operations.
    giving_back: bool,
}

/// The lock of an adopted folder, with the call that gives it back. Let go, whatever the way
/// (a panic of the storage included), it ends the adoption, or leaves the folder adopted for
/// the call that marked one of its points meanwhile (`Registry::end_adoption`).
pub(crate) struct Leaving<'r> {
    registry: &'r Registry,
    token: &'r str,
    /// `None` once put back in the table (`wait`).
    lock: Option<persist::StorageLock>,
}

impl Leaving<'_> {
    /// Its giving back waits on the storage: the lock goes back in the table, for the next run
    /// of the same call.
    fn wait(mut self) {
        let lock = self.lock.take();
        if let Some(adopted) = self
            .registry
            .checkpoint_folders
            .locked()
            .adopted(self.token)
        {
            adopted.lock = lock;
            adopted.giving_back = true;
        }
    }
}

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        if let Some(lock) = self.lock.take() {
            self.registry.end_adoption(self.token, lock);
        }
    }
}

/// A call a test places within a claim.
#[cfg(test)]
pub(crate) type ClaimHook = Box<dyn Fn() + Send + Sync>;

impl CheckpointFolders {
    /// The folders of a registry of token `token`: its own lock created held now, in at most
    /// `lock_attempts` files made aside (`persist.lock_attempts`).
    pub(crate) fn at_freeze(
        storage: &dyn persist::StorageBackend,
        token: &str,
        lock_attempts: u32,
    ) -> Self {
        Self {
            own: folder_lock_path(token)
                .ok()
                .and_then(|path| storage.create_locked(&path, lock_attempts).ok()),
            adopted: Vec::new(),
            resuming: Vec::new(),
            unerased: Vec::new(),
            retained: Vec::new(),
            #[cfg(test)]
            between_adoption_and_mark: None,
        }
    }

    /// Whether `path` is held by this registry: resumed, cleared, or unerasable.
    fn holds(&self, path: &StoragePath) -> bool {
        self.resuming.contains(path) || self.unerased.contains(path)
    }

    /// The folder `token`, when it is adopted.
    fn adopted(&mut self, token: &str) -> Option<&mut Adopted> {
        self.adopted
            .iter_mut()
            .find(|adopted| adopted.token == token)
    }

    /// Whether a checkpoint of the folder `token` is held by this registry.
    fn holds_any_of(&self, token: &str) -> bool {
        self.resuming
            .iter()
            .chain(&self.unerased)
            .any(|path| folder_token(path) == token)
    }
}

/// A checkpoint found on the disk.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Checkpoint {
    /// Its path.
    pub path: StoragePath,
    /// The command of the job.
    pub command: String,
    /// The stage it reached.
    pub stage: u32,
    /// Whether the catalogue changed since: the resume would be refused.
    pub stale: bool,
}

impl Registry {
    /// Starts the job of a call: `pending` and its id. No place, nothing to run it, its track no
    /// longer open in its generation, or refused by the runner, the place goes back free and
    /// the envelope says why.
    pub(crate) fn start_job(&self, envelope: &mut Envelope, decl: &'static CommandDecl) {
        let Some(ready) = self.reserve_ready_job(envelope, decl) else {
            return;
        };
        if let Err(refused) = self.launch_ready(ready) {
            envelope.status = Status::Failed;
            envelope.job = None;
            envelope.error = Some(refused.error);
        }
    }

    /// Readies the job of `envelope` in a place taken now, not started (`ready_job`): its
    /// arguments in JSON written first, before the place is taken, since the code of the
    /// command's type may panic and a place reserved is never held by a local alone meanwhile.
    /// No place, nothing to run it, or its track no longer open in its generation, `None`, and
    /// the envelope says why.
    fn reserve_ready_job(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
    ) -> Option<ReadyJob> {
        let args_json = self.checkpoint_args(envelope, decl);
        let place = match self.reserve_job(envelope.track) {
            Ok(place) => place,
            Err(error) => {
                envelope.fail(error);
                return None;
            }
        };
        self.ready_job(envelope, decl, place, args_json)
    }

    /// Starts the place of a job readied, which makes it visible (`running`), not spawned: its
    /// task. The place not reserved any more, what the job's own envelope took goes back to
    /// `envelope`, failed `internal`, and `None`.
    fn start_ready_job(&self, envelope: &mut Envelope, ready: ReadyJob) -> Option<JobTask> {
        let ReadyJob { place, task } = ready;
        if self.jobs.start_reserved(place).is_none() {
            take_back(envelope, task.envelope);
            envelope.fail(crate::gate::internal());
            return None;
        }
        Some(task)
    }

    /// The arguments of the job of `envelope` in JSON, for its checkpoints only: written by
    /// the code of the command's own type, which may panic, so always before a place
    /// reserved is held by a local alone (§3.7.1).
    fn checkpoint_args(&self, envelope: &Envelope, decl: &CommandDecl) -> Vec<u8> {
        #[cfg(test)]
        self.jobs.panic_if_chosen(ResumePanic::InArgs);
        if decl.resumable != crate::decl::Resumable::Checkpoint {
            return Vec::new();
        }
        envelope
            .args
            .as_deref()
            .map(|args| serde_json::to_vec(&t3dd_reflect::ValueToSerde(args)).unwrap_or_default())
            .unwrap_or_default()
    }

    /// Takes the place of a job before it starts, hidden until then: refused when nothing
    /// runs jobs or the table is full (`busy`, with the delay of the call's `track`).
    pub(crate) fn reserve_job(&self, track: TrackId) -> Result<ReservedPlace, CommandError> {
        if self.runner.get().is_none() {
            return Err(Registry::no_runner());
        }
        let kept = LiveSettings::get(&self.live.job_finished_kept);
        let max_running = LiveSettings::get(&self.live.job_max_running);
        self.jobs
            .claim(kept, max_running)
            .map(ReservedPlace::reserved)
            .ok_or_else(|| self.busy(track))
    }

    /// Gives a place taken and never started back.
    pub(crate) fn free_reserved_place(&self, place: ReservedPlace) {
        self.jobs.give_back(place);
    }

    /// Readies the job of `envelope` in the place taken before, without starting it: the
    /// task holds the job's own envelope and its arguments in JSON (`checkpoint_args`),
    /// written before the place was reserved; `envelope` becomes its `pending`. The job of a
    /// call `job.resume` runs on the band of the command it resumes. With nothing to run it,
    /// the place goes back free and the envelope says why.
    fn ready_job(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        place: ReservedPlace,
        args_json: Vec<u8>,
    ) -> Option<ReadyJob> {
        if self.runner.get().is_none() {
            self.free_reserved_place(place);
            envelope.fail(Registry::no_runner());
            return None;
        }
        // A job of a track belongs to a generation of its table, never 0: its end is applied
        // only by it (`TrackInbound::state`). Refused at once when the track that admitted the
        // call is no longer open in its generation.
        if decl.scope == crate::decl::Scope::Track && !self.job_generation_given(envelope) {
            self.free_reserved_place(place);
            envelope.fail(crate::gate::unknown_track(envelope.track));
            return None;
        }
        let id = place.id();
        // Its client and its command written before its state shows it running.
        if let Some(slot) = self.jobs.slot(id) {
            slot.client.store(envelope.client, Ordering::Release);
            if let Some(command) = envelope.command {
                slot.command.store(command.0, Ordering::Release);
            }
        }
        let priority = envelope
            .spawned
            .as_ref()
            .map_or(decl.priority, |spawned| spawned.asked.priority);
        let mut job_envelope = envelope.hand_over();
        job_envelope.job = Some(id);
        if let Some(prepared) = job_envelope.prepared.as_mut() {
            prepared.job = Some(id);
        }
        job_envelope.stamp = None;
        // Only a prepared command runs its job in a dry run: its storage refuses every change;
        // and the job of a command a provider inscribed, whose provider answers the dry run.
        job_envelope.dry_run = (decl.prepare.is_some() || crate::gate::is_federation_carrier(decl))
            && job_envelope.dry_run;
        if decl.prepare.is_some() {
            // What its preparation warned of goes with its final answer too.
            job_envelope.warnings = envelope.warnings.clone();
        }
        let mut storage = Box::new(StorageLog::new(StorageWake(id.raw().to_word())));
        storage.reads_only = job_envelope.dry_run;
        let control = JobControl::fresh(id, envelope, (0, Vec::new()), args_json, storage);
        // The job of a command a provider inscribed knows its name.
        #[cfg(feature = "federation")]
        let control = JobControl {
            federated: envelope
                .command
                .filter(|_| crate::gate::is_federation_carrier(decl))
                .and_then(|id| self.federated_name_number(id))
                .map_or(0, |raw| raw.saturating_add(1)),
            ..control
        };
        let task = JobTask {
            decl,
            envelope: job_envelope,
            control,
            priority,
        };
        envelope.status = Status::Pending;
        envelope.job = Some(id);
        Some(ReadyJob { place, task })
    }

    /// Starts a job readied: it runs. Refused by the runner, or its place no longer
    /// reserved, the place goes back free, its count of running jobs with it, and its task
    /// comes back with why.
    fn launch_ready(&self, ready: ReadyJob) -> Result<(), Box<SpawnRefused>> {
        let ReadyJob { place, task } = ready;
        let Some(runner) = self.runner.get() else {
            self.free_reserved_place(place);
            let error = Registry::no_runner();
            return Err(Box::new(SpawnRefused { task, error }));
        };
        let Some(id) = self.jobs.start_reserved(place) else {
            let error = crate::gate::internal();
            return Err(Box::new(SpawnRefused { task, error }));
        };
        runner.spawn(task).inspect_err(|_| self.jobs.free_unrun(id))
    }

    /// Readies the job of a prepared command at node S2, once, in a place taken now, in the
    /// order of arrival, and makes it visible at once (`running` for `job.status` and
    /// `job.wait`), before its number is given to a wait or a `pending` goes out: `envelope`
    /// becomes its `pending`. Without a place or nothing to run it, `None`, and the envelope
    /// says why and keeps what its preparation handed on.
    pub(crate) fn ready_prepared(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
    ) -> Option<ReadyPrepared> {
        let ready = self.reserve_ready_job(envelope, decl)?;
        let mut task = self.start_ready_job(envelope, ready)?;
        // Node S2 applies the call at its preparation, in this pass: its end is not applied
        // again.
        task.envelope.recorded = true;
        Some(ReadyPrepared(task))
    }

    /// Gives a prepared job readied back, never spawned: its place free, what its
    /// preparation handed on back in `envelope`, its end still to apply.
    pub(crate) fn unready_prepared(&self, envelope: &mut Envelope, ready: ReadyPrepared) {
        self.jobs.free_unrun(ready.job());
        take_back(envelope, ready.0.envelope);
    }

    /// Spawns a prepared job readied: it runs. Refused, its place goes back free and the
    /// job's own envelope comes back, failed, holding what its preparation handed on: its end
    /// applied gives back what the preparation took.
    pub(crate) fn launch_prepared(&self, ready: ReadyPrepared) -> Result<(), Box<Envelope>> {
        let ReadyPrepared(task) = ready;
        let id = task.control.id;
        let refused = match self.runner.get() {
            Some(runner) => runner.spawn(task),
            None => Err(Box::new(SpawnRefused {
                task,
                error: Registry::no_runner(),
            })),
        };
        refused.map_err(|refused| {
            self.jobs.free_unrun(id);
            let SpawnRefused { task, error } = *refused;
            let mut envelope = task.envelope;
            envelope.job = None;
            envelope.fail(error);
            envelope
        })
    }

    fn end_job(&self, slot: &JobSlot, state: JobState) {
        self.jobs.release();
        slot.ended.store(
            self.jobs.ends.fetch_add(1, Ordering::AcqRel) + 1,
            Ordering::Release,
        );
        slot.state.store(state.byte(), Ordering::Release);
        // Against the walk of the stop (`cancel_jobs_for_the_stop`): one of the two sees the other.
        fence(Ordering::SeqCst);
        if self.jobs.stop_waits.load(Ordering::Relaxed) {
            self.wake_service();
        }
    }

    /// Runs one step of a job: what the runner of the facade calls, on the band of the
    /// job's priority.
    pub fn step_job(&self, mut task: JobTask) -> JobPoll {
        let Some(slot) = self.jobs.slot(task.control.id) else {
            return JobPoll::Done;
        };
        // The job of a command a provider inscribed: handed to the transport, then ended by its
        // answer, never by a handler here (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
        #[cfg(feature = "federation")]
        if crate::gate::is_federation_carrier(task.decl) {
            return self.step_federated(slot, task);
        }
        if task.envelope.spawned.as_ref().is_some_and(|spawned| {
            matches!(spawned.resume, crate::envelope::ResumeStep::Clearing(_))
        }) {
            // A job resumed from a checkpoint wrote its first point of its own, durable, or
            // comes to its end: its old point goes, in the very next pass, a pass of its own,
            // before anything else (its last step, a cancel, a pause, its next step, its
            // sleep). Not a step: the sleep a step asked is left as it is. A job paused that
            // runs again says `job.resumed`, never a job that ends (a cancel that took it up
            // from its pause leaves its state paused until its end).
            if task.control.closing.is_none() {
                self.resumed(slot, &task.control);
            }
            return self.clear_resumed_point(slot, task);
        }
        // A step of the job begins: it sleeps until no step, whoever woke it. Relaxed: a
        // boundary that still reads the old step wakes it once too often, no more, and a sleep
        // of this step comes after on this thread, in the order of the same word.
        if slot.asleep_until.load(Ordering::Relaxed) != NO_SLEEPER_DUE {
            slot.asleep_until.store(NO_SLEEPER_DUE, Ordering::Relaxed);
        }
        if task.control.ending {
            return self.post_job_end(slot, task);
        }
        if let Some((state, _)) = task.control.closing {
            return self.close_job(slot, task, state);
        }
        if slot.cancel.load(Ordering::Acquire) {
            task.envelope.fail(cancelled());
            return self.close_job(slot, task, JobState::Cancelled);
        }
        if slot.pause.load(Ordering::Acquire) {
            // One atomic change of state: a wake that came late takes up a job paused
            // already, which says `job.paused` once.
            if slot.state.swap(JobState::Paused.byte(), Ordering::AcqRel) != JobState::Paused.byte()
            {
                self.job_paused_or_resumed(CoreTopic::JobPaused, &task.control);
            }
            #[cfg(test)]
            if let Some(hook) = self.jobs.before_paused_kept.get() {
                hook(self, task.control.id);
            }
            return self.park(slot, task, Parking::Pause);
        }
        // A job paused that runs again, whoever took it up (a resume, or a wake that came
        // between the pause and the resume): `job.resumed` once, by the change of state.
        self.resumed(slot, &task.control);
        let Some((args, mut result)) = task.envelope.take_call_parts() else {
            return self.close_job(slot, task, JobState::Failed);
        };
        slot.forget_storage_wake();
        // A wake of a sleep before this step is spent: only one after it wakes its sleep.
        slot.forget_sleep_wake();
        task.control.storage.rewind();
        if let Some(prepared) = task.envelope.prepared.as_mut() {
            // A step run again stages again what it would write.
            prepared.clear_staged();
        }
        let mut warnings = Warnings::default();
        // The handler under the catch of a panic (§3.7.1): the job is lent to it, never moved
        // into the catch, so that a panic leaves it here, to close in failure and answer its
        // call. Nothing allocated and no lock when nothing panics.
        let caught = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            self.run_step(&mut task, args.as_ref(), result.as_mut(), &mut warnings)
        }));
        task.envelope.args = Some(args);
        task.envelope.result = Some(result);
        let outcome = match caught {
            Ok(outcome) => outcome,
            Err(payload) => {
                for code in warnings.codes() {
                    task.envelope.warnings.push(*code);
                }
                let what = format!("the handler of the command {}", task.decl.name);
                return self.close_after_panic(slot, task, &what, payload.as_ref());
            }
        };
        if task.control.storage.is_waiting() {
            // An operation of storage answers later: the step runs again from its start
            // once it has; its warnings come with that run.
            return self.park(slot, task, Parking::Wait);
        }
        if let Some(prepared) = task.envelope.prepared.as_mut() {
            // Only a step that ended well says, in the plan of a dry run, what it would write.
            if outcome.is_ok() {
                prepared.commit_staged();
            } else {
                prepared.clear_staged();
            }
        }
        task.control.storage.clear();
        for code in warnings.codes() {
            task.envelope.warnings.push(*code);
        }
        if outcome.is_ok()
            && let Some(resumed) = task
                .envelope
                .spawned
                .as_mut()
                .and_then(crate::envelope::SpawnedCall::take_ready)
        {
            // The step of a call `job.resume` read its point: its job becomes the job resumed.
            return self.take_up_resumed(slot, task, *resumed);
        }
        // A job resumed wrote its first point of its own, durable: its old point goes at the
        // very next pass (a step that goes on, ends or fails comes to it first; a step that
        // sleeps sleeps once it is erased).
        let clearing = task.control.point_durable
            && task
                .envelope
                .spawned
                .as_mut()
                .is_some_and(crate::envelope::SpawnedCall::clearing_due);
        match outcome {
            // Taken again at once: the erasing first, then the sleep (`sleeping` kept).
            Ok(JobStep::Continue) if task.control.sleeping && clearing => JobPoll::Continue(task),
            Ok(JobStep::Continue) if task.control.sleeping => {
                task.control.sleeping = false;
                #[cfg(test)]
                if let Some(hook) = self.jobs.before_sleep_kept.get() {
                    hook(self, task.control.id);
                }
                self.park(slot, task, Parking::Sleep)
            }
            Ok(JobStep::Continue) => JobPoll::Continue(task),
            Ok(JobStep::Done) => {
                if task.decl.apply.is_none()
                    && task.envelope.status == Status::Pending
                    && !task.control.answers_pending
                {
                    task.envelope.status = Status::Done;
                    #[cfg(feature = "federation")]
                    if task.control.unchanged {
                        task.envelope.status = Status::Unchanged;
                    }
                }
                self.close_job(slot, task, JobState::Finished)
            }
            Err(error) => {
                task.envelope.fail(error);
                self.close_job(slot, task, JobState::Failed)
            }
        }
    }

    /// Closes a job in failure after a panic `what` gave (the handler of its command, or the
    /// erasing of the point it resumes from): a defect of the engine, answered `internal`
    /// (§3.5.3) and written once to the journal, off every frame: once per job. The way of an
    /// error, but the step is never run again, even with an operation of storage in flight:
    /// `close_job` settles it.
    fn close_after_panic(
        &self,
        slot: &JobSlot,
        mut task: JobTask,
        what: &str,
        payload: &(dyn core::any::Any + Send),
    ) -> JobPoll {
        let panic = t3dd_base::panic_text(payload);
        t3dd_journal::journal!(
            error,
            "command",
            "{} panicked in the job {}: a defect of the engine; the job is closed in failure and its call answered command.internal: {}",
            what,
            task.control.id.to_string(),
            panic
        );
        // The runner, told on the thread of the panic, lets go what it keeps of it.
        if let Some(runner) = self.runner.get() {
            runner.handler_panicked();
        }
        task.envelope.fail(built(
            codes::INTERNAL,
            format!("a defect of the engine: {what} panicked: {panic}"),
        ));
        if let Some(prepared) = task.envelope.prepared.as_mut() {
            prepared.clear_staged();
        }
        self.close_job(slot, task, JobState::Failed)
    }

    /// The job of a call `job.resume` becomes the job resumed, once its step read the point
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3 and §3.7.1): the same number, the
    /// same place of the table and of the runner, nothing given back nor counted again. It
    /// takes the command resumed, its own envelope (the case put back in it, the old point
    /// kept until the command writes its first point of its own; the warnings of the call),
    /// and a control of its own: its invocation, its track and its scopes, never the call's;
    /// the stage and the state of the point, its arguments in JSON, the same log of storage,
    /// emptied. The table shows the command and the stage of the point at once. The call has
    /// no end of its own: its answer, `pending`, went already.
    fn take_up_resumed(
        &self,
        slot: &JobSlot,
        task: JobTask,
        resumed: crate::envelope::ResumedJob,
    ) -> JobPoll {
        let JobTask {
            envelope: mut call,
            control,
            priority,
            ..
        } = task;
        let crate::envelope::ResumedJob {
            decl,
            stage,
            state,
            args_json,
            mut envelope,
            path,
        } = resumed;
        envelope.job = Some(control.id);
        // What the call warned of goes with the end of the job, the one answer to come.
        envelope.warnings = core::mem::take(&mut call.warnings);
        // The case, with the mark and the folder, goes on in the job's own envelope; the old
        // point stays until the command writes its first point of its own.
        envelope.spawned = call.spawned.take();
        if let Some(case) = envelope.spawned.as_mut() {
            case.resume = crate::envelope::ResumeStep::Kept(path);
        }
        // A job of a track belongs to a generation of its table, never 0: the job resumed is
        // asked from elsewhere (its envelope carries none), so it takes the generation open
        // now, or the next to open, and is never refused for it (`job_generation_given`).
        if decl.scope == crate::decl::Scope::Track {
            let given = self.job_generation_given(&mut envelope);
            debug_assert!(given, "an envelope without a generation is never refused");
        }
        if let Some(command) = envelope.command {
            slot.command.store(command.0, Ordering::Release);
        }
        slot.stage.store(stage, Ordering::Release);
        let control = JobControl::fresh(
            control.id,
            &envelope,
            (stage, state),
            args_json,
            control.storage,
        );
        JobPoll::Continue(JobTask {
            decl,
            envelope,
            control,
            priority,
        })
    }

    /// The pass of a job resumed once the command wrote its first point of its own, or once
    /// the job comes to its end (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1): the old point is
    /// erased, then its mark given back (a point that cannot be erased stays marked for the
    /// life of the registry, `command.io_failed` said with the end of the job), then an
    /// adopted folder given back; an operation that waits on the storage keeps the job aside,
    /// to run this pass again at its wake. Under the same catch of a panic as the step of a
    /// handler: a panic here gives back what the case still holds, the old point staying if
    /// it was not erased yet, and closes the job in failure. Done, the case is emptied and the
    /// pass stops: the next step of the command, or its last, runs at the next pass, with a
    /// fresh log, never on the answers of this one; a job whose step asked to sleep sleeps
    /// now, and a wake that came meanwhile takes it up at once.
    fn clear_resumed_point(&self, slot: &JobSlot, mut task: JobTask) -> JobPoll {
        // A wake of the storage that came before this pass is forgotten, as for any run
        // again; a wake of its sleep, read after in one exchange, is kept in mind: it comes
        // only once. `wake_job` raises the second before the first: whatever the moment of a
        // wake, one of the two reads sees it.
        slot.forget_storage_wake();
        #[cfg(test)]
        if let Some(hook) = self.jobs.between_wakes_of_clearing.get() {
            hook(self, task.control.id);
        }
        if slot.sleep_woken.swap(false, Ordering::SeqCst) && task.control.sleeping {
            task.control.woken_while_clearing = true;
        }
        task.control.storage.rewind();
        let caught = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            self.clear_point(&mut task);
        }));
        if let Err(payload) = caught {
            // Given back now: the end of the job never runs the erasing again.
            let spawned = task.envelope.spawned.take();
            if let Some(spawned) = &spawned {
                self.give_case_back(spawned);
            }
            let what = match spawned
                .as_ref()
                .and_then(crate::envelope::SpawnedCall::old_point)
            {
                Some(path) => format!("the erasing of the resumed checkpoint {path}"),
                None => "the erasing of a resumed checkpoint".to_owned(),
            };
            return self.close_after_panic(slot, task, &what, payload.as_ref());
        }
        if task.control.storage.is_waiting() {
            return self.park(slot, task, Parking::Wait);
        }
        task.control.storage.clear();
        task.envelope.spawned = None;
        let woken = core::mem::take(&mut task.control.woken_while_clearing);
        // The sleep its step asked, once the old point is gone (a job that closes sleeps no
        // more: `close_job`).
        if core::mem::take(&mut task.control.sleeping) {
            // Taken up at once when a wake of its sleep came meanwhile, or when it is
            // cancelled (its next pass closes it); kept aside until a wake otherwise.
            if woken || slot.cancel.load(Ordering::Acquire) {
                return JobPoll::Continue(task);
            }
            #[cfg(test)]
            if let Some(hook) = self.jobs.before_sleep_kept.get() {
                hook(self, task.control.id);
            }
            // A cancel that comes after the read above is read again once kept.
            return self.park(slot, task, Parking::Sleep);
        }
        JobPoll::Continue(task)
    }

    /// Erases the point a job resumes from and gives its adopted folder back, through the log
    /// of the job: run again from its start after a wait on the storage, the same operations,
    /// each mark given back once.
    fn clear_point(&self, task: &mut JobTask) {
        #[cfg(test)]
        self.jobs.panic_if_chosen(ResumePanic::InClearing);
        let JobTask {
            envelope, control, ..
        } = task;
        let Some(spawned) = envelope.spawned.as_mut() else {
            return;
        };
        let crate::envelope::ResumeStep::Clearing(path) = &spawned.resume else {
            return;
        };
        let mut files = StorageCalls::new(self.storage(), &mut control.storage);
        match files.remove(path) {
            Err(error) if error.waiting => return,
            Err(error) if !error.not_found => {
                if spawned.marked.take().is_some() {
                    self.mark_unerased(path);
                }
                envelope.warnings.push(codes::IO_FAILED);
                return;
            }
            _ => {}
        }
        if spawned.marked.take().is_some() {
            self.unmark_resuming(path);
        }
        // An error is a warning of the job, never its error; a wait runs the pass again.
        match self.give_adopted_back(&mut files, &folder_token(path), &mut spawned.giving_back) {
            Err(error) if error.code() != codes::STORAGE_WAITING => {
                envelope.warnings.push(codes::IO_FAILED);
            }
            _ => {}
        }
    }

    /// The last step of a job, toward `state`: an answer an earlier step waits on is taken
    /// first (none is ever left with the storage); then its checkpoint is erased through
    /// its log, each operation awaited (kept when cancelled, to resume); then its end goes:
    /// posted to the boundary of its track, or delivered. A death meanwhile leaves the
    /// checkpoint, resumable.
    fn close_job(&self, slot: &JobSlot, mut task: JobTask, state: JobState) -> JobPoll {
        slot.forget_storage_wake();
        // Its end: it sleeps until no step, so that no boundary wakes a later job of its place
        // for this sleep.
        slot.asleep_until.store(NO_SLEEPER_DUE, Ordering::Relaxed);
        // A sleep is for a step that goes on: a job that ends never waits for a wake.
        task.control.sleeping = false;
        let settled = task.control.closing.is_some_and(|(_, settled)| settled);
        task.control.closing = Some((state, settled));
        // An operation of a step that waits is answered first, never left with the storage:
        // a job refused by a runner that stops comes here before any other operation (its
        // last step not begun: `close_refused`), and asks none after.
        if !settled {
            if !task.control.storage.settle(self.storage()) {
                return self.park(slot, task, Parking::Wait);
            }
            task.control.storage.clear();
            task.control.closing = Some((state, true));
        }
        // Cancelled, or refused by a runner that stops (the engine stopping): every point is
        // kept, to resume; none is erased by this end.
        let keeps_points = state == JobState::Cancelled || task.control.stopped;
        if state == JobState::Cancelled && !task.control.stopped {
            // Cancelled while the first point of its own of a job resumed was being written:
            // when that point is there, durable, the old one goes, never two points left for
            // one job (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1).
            self.check_cancelled_point(&mut task);
            if task.control.storage.is_waiting() {
                return self.park(slot, task, Parking::Wait);
            }
            task.control.storage.clear();
        }
        let erases_old =
            !task.control.stopped && (state != JobState::Cancelled || task.control.point_durable);
        if erases_old
            && task
                .envelope
                .spawned
                .as_mut()
                .is_some_and(crate::envelope::SpawnedCall::clearing_due)
        {
            // A job resumed comes to its end: its old point goes first, in a pass of its own
            // (`step_job` runs it before this last step, taken again at the next pass);
            // cancelled before a point of its own is durable, or stopped, it stays, to resume.
            // The log is left as it is: empty when the erasing is due now, and holding the
            // operation the erasing waits on when this last step comes back to it (a refusal
            // of the runner meanwhile), which its next run replays.
            return JobPoll::Continue(task);
        }
        if !keeps_points && let Some(checkpoint) = task.control.checkpoint.clone() {
            task.control.storage.rewind();
            let removed =
                StorageCalls::new(self.storage(), &mut task.control.storage).remove(&checkpoint);
            if task.control.storage.is_waiting() {
                return self.park(slot, task, Parking::Wait);
            }
            if removed.is_err_and(|error| !error.not_found) {
                task.envelope.warnings.push(codes::IO_FAILED);
            }
            task.control.checkpoint = None;
        }
        task.control.storage.clear();
        task.control.closing = None;
        // The end of a prepared command is applied whatever became of its job: it gives back
        // what its preparation took, and the envelope keeps the failure.
        let applied = task.decl.apply.is_some()
            && (state == JobState::Finished || task.decl.prepare.is_some());
        if applied {
            if let Some(prepared) = task.envelope.prepared.as_mut() {
                prepared.outcome = state;
            }
            task.control.ending = true;
            // No step comes after: what the command kept between its steps goes before its end is
            // said, so a caller that starts another at once finds free what this one held.
            task.control.state = None;
            slot.state
                .store(JobState::Finishing.byte(), Ordering::Release);
            return self.post_job_end(slot, task);
        }
        self.finish_job(slot, task, state);
        JobPoll::Done
    }

    /// For a job resumed cancelled while its old point is kept and a point of its own was
    /// asked of the storage: looks, through the log, whether that point is there and durable
    /// (its presence, then the sync of its folder when the writes are synced), and sets the
    /// flag of the job when it is. Known durable already, or nothing to look at: no operation.
    /// An operation that waits leaves the log waiting.
    fn check_cancelled_point(&self, task: &mut JobTask) {
        let kept = task
            .envelope
            .spawned
            .as_ref()
            .is_some_and(|case| matches!(case.resume, crate::envelope::ResumeStep::Kept(_)));
        let control = &mut task.control;
        if !kept || control.point_durable {
            return;
        }
        let Some(point) = control.checkpoint.as_ref() else {
            return;
        };
        control.storage.rewind();
        let mut files = StorageCalls::new(self.storage(), &mut control.storage);
        let full_sync = self.persist_sync() == PersistSync::Full;
        let durable = files.exists(point).and_then(|there| {
            if there && full_sync {
                files.sync_folder(&point.folder()).map(|()| true)
            } else {
                Ok(there)
            }
        });
        // A real error of the storage is said (`command.io_failed`); a wait runs it again.
        match durable {
            Ok(durable) => control.point_durable = durable,
            Err(error) if !error.waiting => task.envelope.warnings.push(codes::IO_FAILED),
            Err(_) => {}
        }
    }

    /// Runs the handler of a job once, with the files of its log.
    fn run_step(
        &self,
        task: &mut JobTask,
        args: &dyn Reflect,
        result: &mut dyn Reflect,
        warnings: &mut Warnings,
    ) -> Result<JobStep, CommandError> {
        let track = task.envelope.track;
        let invocation = task.envelope.invocation;
        let (mut unchanged, mut pending) = (false, false);
        let outcome = match task.decl.entry {
            Entry::Background { run, .. } => {
                let mut ctx = JobCtx {
                    registry: self,
                    control: &mut task.control,
                    warnings,
                    prepared: task.envelope.prepared.as_deref_mut(),
                };
                return run(args, result, &mut ctx);
            }
            entry => {
                let site = CallSite {
                    files: Some(&mut *task.control.storage),
                    // What the handler keeps of the job it starts (the mark of a point, a folder
                    // adopted, where a resume stands) stays in the job's own envelope, for the
                    // next run of the call and for its end, even through a panic.
                    spawned: Some(&mut task.envelope.spawned),
                    dry_run: task.envelope.dry_run,
                    prepared: task.envelope.prepared.as_deref_mut(),
                    ..CallSite::plain(
                        self,
                        track,
                        t3dd_base::TickIndex(0),
                        warnings,
                        invocation,
                        task.envelope.grants,
                    )
                };
                let applied = match entry {
                    Entry::Persist(handler) => {
                        handler(args, result, &mut PersistCtx { site, world: None })
                    }
                    Entry::Observe(handler) => {
                        handler(args, result, &mut ObserveCtx { site, world: None })
                    }
                    Entry::Control(handler) => {
                        handler(args, result, &mut ControlCtx { site, world: None })
                    }
                    Entry::Destroy(handler) => {
                        handler(args, result, &mut DestroyCtx { site, world: None })
                    }
                    _ => Err(crate::gate::internal()),
                };
                applied.map(|applied| {
                    unchanged = applied == crate::decl::Applied::Unchanged;
                    pending = applied == crate::decl::Applied::Pending;
                    JobStep::Done
                })
            }
        };
        if unchanged {
            task.envelope.status = Status::Unchanged;
        }
        // It started a job of its own: its one answer says so, `pending`.
        task.control.answers_pending = pending;
        outcome
    }

    /// Keeps a job until it is taken again: by `job.resume`, or by the service of storage
    /// when the operation it waits on ends. A wake that came while it parked takes it again
    /// at once.
    fn park(&self, slot: &JobSlot, task: JobTask, parking: Parking) -> JobPoll {
        if let Err(task) = slot.parked.push(task) {
            // The one place is the job's own: a second task of the same job cannot be.
            drop(task);
            return JobPoll::Parked;
        }
        // The keeping, then the reading of the asks: an ask (`resume_job`, `wake_job`,
        // `cancel_job`) writes its flag, then looks for the task. A full fence on each side,
        // between the write and the read, makes one of the two see the other on every
        // machine: the language says it, not a processor. One fence per keeping: a step that
        // goes on never comes here.
        fence(Ordering::SeqCst);
        // Read again once kept: a resume or a wake that came between the decision and the
        // keeping found nothing to take, and takes it now; and, for a pause or a sleep, a
        // cancel, whose task ends at its next step, as `cancel_job` hands it: a cancel that
        // came between the step's read and the keeping found nothing to take, and a sleep may
        // never be woken. A job that waits on its storage is woken by it, and sees its cancel
        // then: read again for it, the cancel would take it up at each keeping, for ever.
        let paused = parking == Parking::Pause;
        let cancelled = parking != Parking::Wait && slot.cancel.load(Ordering::Acquire);
        let resumed = paused && !slot.pause.load(Ordering::Acquire);
        let woken = !paused
            && slot.storage_woken.load(Ordering::Acquire)
            && !slot.pause.load(Ordering::Acquire);
        if (cancelled || resumed || woken)
            && let Some(task) = slot.parked.pop()
        {
            if resumed {
                self.resumed(slot, &task.control);
            }
            return JobPoll::Continue(task);
        }
        JobPoll::Parked
    }

    /// The end of a job whose track is gone, or closed or born again at its place since the job
    /// started: it is never applied to another generation; the job fails `unknown_track`, its
    /// place given back, its end said.
    fn fail_gone_track(
        &self,
        slot: &JobSlot,
        decl: &'static CommandDecl,
        mut envelope: Box<Envelope>,
        control: JobControl,
        priority: JobPriority,
    ) -> JobPoll {
        envelope.fail(crate::gate::unknown_track(envelope.track));
        let task = JobTask {
            decl,
            envelope,
            control,
            priority,
        };
        self.finish_job(slot, task, JobState::Failed);
        JobPoll::Done
    }

    /// The end of a job whose command applies it at a boundary: its envelope goes, with
    /// what the job made, into the queue of its track as an internal continuation; the job
    /// is finished only once applied. The global queue full, the end goes to the list of the
    /// ends from the workers, which node S2 takes at its next pass; the queue of its track
    /// full, the job sleeps among the ends waiting for room of that track, and the end of its
    /// boundary wakes it once its read made room.
    fn post_job_end(&self, slot: &JobSlot, task: JobTask) -> JobPoll {
        let JobTask {
            decl,
            mut envelope,
            control,
            priority,
        } = task;
        envelope.kind = crate::envelope::CallKind::JobEnd;
        // A job of a prepared command that failed or was cancelled keeps its failure through
        // the end applied.
        if envelope.status != Status::Failed {
            envelope.status = Status::Pending;
        }
        // The queue, and the track whose boundary reads it: node S2 reads the global queue in
        // the service lot of the main track, never its boundary.
        let global = decl.scope == crate::decl::Scope::Global;
        let (tracked, read_by) = if global {
            (None, TrackId::MAIN)
        } else {
            let Some(inbound) = self.track(envelope.track) else {
                return self.fail_gone_track(slot, decl, envelope, control, priority);
            };
            (Some(inbound), envelope.track)
        };
        // The queue of a track: its one way in (`deposit`), which answers an end that comes as
        // the track closes; the global queue, pushed.
        let pushed = match tracked {
            Some(inbound) => {
                let generation = envelope.generation;
                self.deposit(inbound, read_by, generation, envelope)
            }
            None => self
                .global_queue
                .push(envelope)
                .map_err(crate::boundary::Deposit::Full),
        };
        match pushed {
            Ok(()) => {
                self.wake();
                // An end for a boundary or for node S2: the service runs for it, a host at
                // rest included (the main track of a host without a track has no step that
                // would come by itself); one wake between two reads of the queue. An end for
                // node S2 raises the mark of the global work, never the one of the main track:
                // its service lot serves it, never the simulation of that track.
                if global {
                    self.wake_service();
                } else {
                    self.wake_service_on(read_by);
                }
                JobPoll::Parked
            }
            // The table of its track closed, or born again at its place, since the job started:
            // its end is never applied to another generation; the job fails, its place given
            // back, its end said.
            Err(crate::boundary::Deposit::Gone(envelope)) => {
                self.fail_gone_track(slot, decl, envelope, control, priority)
            }
            Err(crate::boundary::Deposit::Full(mut envelope)) => {
                // The global queue full: the end joins the list of the ends of the workers,
                // which holds a place per job and node S2 takes at its next pass, and the
                // service is asked for it through the mark of the global work. Sleeping until
                // the next pass would not do: on a host at rest nothing else would come.
                if global {
                    envelope.counted = false;
                    match self.ends_from_workers.push(envelope) {
                        Ok(()) => {
                            self.wake();
                            self.wake_service();
                            return JobPoll::Parked;
                        }
                        // A place per job: refused only if more ends went on than the table
                        // holds jobs; the end then sleeps as the end of a track does.
                        Err(back) => envelope = back,
                    }
                }
                // The queue of its track full: the job sleeps in the list of that track until
                // the end of its boundary, once its read made room (`wake_ends_waiting_room`),
                // never a turn for nothing.
                let job = control.id;
                let task = JobTask {
                    decl,
                    envelope,
                    control,
                    priority,
                };
                // Only a wake that comes from now on takes it again: an old one is spent.
                slot.forget_storage_wake();
                let Some(inbound) = self.track(read_by) else {
                    return JobPoll::Continue(task);
                };
                // At most one entry per job: listed already (it took itself up and found the
                // queue full again), it is not listed twice, and looks at the room all the
                // same.
                let generation = job.raw().generation().get();
                let listed = slot.room_listed.swap(generation, Ordering::SeqCst) == generation;
                if !listed && inbound.ends_waiting_room.push(job).is_err() {
                    // A place per job: never full.
                    slot.room_listed.store(0, Ordering::SeqCst);
                    return JobPoll::Continue(task);
                }
                // Against the end of the boundary, which reads the queue then looks at this
                // list, and against the closing for good, which writes the word `state` of the
                // track (`close_state`) then empties this list (`wake_every_end_waiting_room`): one of the two sees the other. Room
                // made already, or the track closed, the job takes itself up again — closed, its
                // end finds no track and ends that no track is open.
                fence(Ordering::SeqCst);
                let queue = tracked.map_or(&self.global_queue, |tracked| &tracked.inbound);
                if !queue.is_full()
                    || !crate::registry::is_open(inbound.state.load(Ordering::Relaxed))
                {
                    self.wake_job(job);
                }
                self.park(slot, task, Parking::Wait)
            }
        }
    }

    /// The end of a job applied at the boundary of its track: its state and the code of
    /// its failure set, in atomic words only; the endpoint keeps its envelope as it takes
    /// it out. The boundary puts the envelope out.
    pub(crate) fn job_applied(&self, envelope: &Envelope) {
        let Some(slot) = envelope.job.and_then(|id| self.jobs.slot(id)) else {
            return;
        };
        if slot.end_told.swap(true, Ordering::AcqRel) {
            return;
        }
        slot.progress.store(PERMILLE_DONE, Ordering::Release);
        self.keep_job_error(slot, envelope);
        // Cancelled before its end, or its end cancelled by the stop of the host.
        let cancelled = envelope.error_code() == Some(codes::CANCELLED)
            || envelope
                .prepared
                .as_ref()
                .is_some_and(|prepared| prepared.outcome == JobState::Cancelled);
        let state = if cancelled {
            JobState::Cancelled
        } else if envelope.status == Status::Failed {
            JobState::Failed
        } else {
            JobState::Finished
        };
        self.end_job(slot, state);
        if let Some(job) = envelope.job {
            self.job_event(
                true,
                job,
                envelope.invocation,
                envelope.track,
                [u64::from(state.byte()), 0],
            );
        }
    }

    /// Goes on as a job with a call whose handler reached files on the thread of its caller: the
    /// handler runs again in the job, from its start, with a fresh result. The caller holds the
    /// `pending` in hand, ahead of anything the job sends.
    pub(crate) fn continue_as_job(&self, envelope: &mut Envelope, decl: &'static CommandDecl) {
        self.fresh_for_job(envelope, decl);
        self.start_job(envelope, decl);
    }

    /// Readies the job of a call whose handler reached files at a boundary, at node 1, node 2
    /// or node S2, and makes it visible at once (`running`), as `ready_prepared` does, before
    /// its number goes out in its `pending`: a `job.wait` or `job.status` that reads that
    /// number finds it. It is not spawned yet: `envelope` becomes its `pending`, which carries
    /// it (`Envelope::launch`) and goes out first, by the way of any answer of its node, lock-free
    /// (`launch_continued`), so that the end of the job, sent by its thread, can never pass it.
    /// `None`: the job did not ready, and the envelope says why.
    pub(crate) fn ready_continued(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
    ) -> Option<ContinuedJob> {
        self.fresh_for_job(envelope, decl);
        let ready = self.reserve_ready_job(envelope, decl)?;
        let task = self.start_ready_job(envelope, ready)?;
        Some(ContinuedJob {
            task: Some(task),
            refused: std::sync::Arc::clone(&self.refused),
            global_wake_asked: std::sync::Arc::clone(&self.global_wake_asked),
            service_waker: std::sync::Arc::clone(&self.service_waker),
        })
    }

    /// Spawns the job of a call gone on as a job at a boundary, once its `pending` entered a
    /// queue out: the end of the job, sent by its thread, then comes after it. Refused by the
    /// runner, the job, known since its `pending`, is closed as any job the runner refuses
    /// (`close_refused`): it ends failed, or cancelled when the engine stops, its end recorded
    /// and sent; off the frame, by the pass of node S2 the table of refusals asks for
    /// (`spawn_or_refuse`), that table holding a place per job. No lock, nothing allocated.
    pub(crate) fn launch_continued(&self, job: ContinuedJob) {
        #[cfg(test)]
        crate::boundary::test_pause(&crate::boundary::AFTER_PENDING_SENT);
        let mut job = job;
        let Some(task) = job.task.take() else {
            return;
        };
        let Some(slot) = self.jobs.slot(task.control.id) else {
            // Its place was taken and started (`ready_continued`): never missing. Were it so,
            // its end goes out the lock-free way its `pending` went, never by `send_out`: the
            // queue full, it is let go.
            debug_assert!(false, "the place of a job gone on at a boundary is missing");
            let mut end = task.envelope;
            end.job = None;
            end.fail(crate::gate::internal());
            if let Err(end) = self.send_local(end) {
                let _let_go = self.push_out(end);
            }
            return;
        };
        self.spawn_or_refuse(slot, task);
    }

    /// What a call takes before it goes on as a job: a fresh result, no warning, and, for a call
    /// of a local source whose declaration announced no job, the place of the end of its job,
    /// when its source has one (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    fn fresh_for_job(&self, envelope: &mut Envelope, decl: &'static CommandDecl) {
        envelope.result = decl.result.default_value.map(|make| make());
        envelope.warnings = Warnings::default();
        self.promise_one_more(envelope, decl);
    }

    /// Gives back, in memory, what the case of a resume still holds: the mark of the point it
    /// did not erase, and the folder it adopted and did not give back; their files stay.
    fn give_case_back(&self, spawned: &crate::envelope::SpawnedCall) {
        if let Some(path) = &spawned.marked {
            self.unmark_resuming(path);
        }
        // The folder of the old point, kept or being erased, or of the point marked.
        let token = spawned
            .old_point()
            .or(spawned.marked.as_ref())
            .map(folder_token);
        self.leave_adopted(token.as_deref(), spawned.giving_back.as_deref());
    }

    fn finish_job(&self, slot: &JobSlot, mut task: JobTask, state: JobState) {
        if slot.end_told.swap(true, Ordering::AcqRel) {
            // A step that outlived the scheduler: the stop told its end (`end_jobs_left`).
            return;
        }
        // The case of a job that waited for a provider outside the host waits for no one any
        // more: its answer, come or late, is let go (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
        #[cfg(feature = "federation")]
        self.release_provider_case(task.control.id);
        // What a resume marked and did not erase, and a folder it adopted and did not give
        // back, go back, in memory: the storage was left at its last step, through its log.
        // Its one place is the job's own, given back by `end_job`.
        if let Some(housekeeping) = task.control.housekeeping.take() {
            for path in housekeeping.chosen.iter().flatten() {
                self.unmark_resuming(path);
            }
        }
        if let Some(spawned) = task.envelope.spawned.take() {
            self.give_case_back(&spawned);
        }
        self.close_script_job(task.control.id, task.control.state.as_deref_mut());
        // Before its end is said, as in `close_job`.
        task.control.state = None;
        self.job_event(
            true,
            task.control.id,
            task.control.invocation,
            task.control.track,
            [u64::from(state.byte()), 0],
        );
        task.envelope.args = None;
        // The dry run of a prepared command answers its plan; what its preparation handed on
        // goes now, never kept in an envelope waiting to be read.
        task.envelope.settle_dry_run();
        task.envelope.release_prepared();
        slot.progress.store(PERMILLE_DONE, Ordering::Release);
        self.keep_job_error(slot, &task.envelope);
        if task.control.answers_pending && state == JobState::Finished {
            // It reran a call whose answer (`pending`) its caller has already, and whose
            // result comes by the job it started: kept for `job.status`, never sent twice.
            slot.keep_outcome(task.control.id, Box::new(task.envelope.duplicate()));
            // Never sent: the places of a local source it holds go back now.
            self.release_local(&mut task.envelope);
            self.end_job(slot, state);
            return;
        }
        self.end_job(slot, state);
        self.send_out(task.envelope);
    }

    /// How many jobs are under way, running, paused or finishing: what a host that closes its
    /// registry would stop.
    pub fn jobs_under_way(&self) -> usize {
        self.jobs
            .listed()
            .filter_map(|id| self.job_info(id))
            .filter(|info| !info.state.is_over())
            .count()
    }

    /// What `job.status` reads.
    pub fn job_info(&self, id: JobId) -> Option<JobInfo> {
        let slot = self.jobs.slot(id)?;
        let state = JobState::from_word(slot.state.load(Ordering::Acquire));
        (state != JobState::Free).then(|| JobInfo {
            state,
            progress: slot.progress.load(Ordering::Acquire),
            stage: slot.stage.load(Ordering::Acquire),
            command: slot.command.load(Ordering::Acquire),
        })
    }

    /// The invocation of a job a command starts (an export to a path, a resume from a
    /// checkpoint): its own, never the command's, so that each has one answer. Drawn from
    /// the caller's source, its answer then reaches it; without one (the command runs in a
    /// job), from the engine's.
    pub(crate) fn job_invocation(
        &self,
        source: Option<&mut crate::endpoint::CallSource>,
    ) -> InvocationId {
        match source {
            Some(source) => source.next_invocation(),
            None => InvocationId {
                source: crate::ids::SourceId::ENGINE,
                seq: self.counters.next_job_invocation(),
            },
        }
    }

    /// Keeps the final envelope of a job as the endpoint takes it out: off every frame. A
    /// `job.wait` that waits for this result is answered by the service of the waits that
    /// follows the take, in the same round of the endpoint (`service_waits`): no wake of the
    /// endpoint for it, which would only bring an empty round.
    pub(crate) fn keep_job_outcome(&self, envelope: &Envelope) {
        if envelope.status == Status::Pending {
            return;
        }
        if let Some(job) = envelope.job
            && let Some(slot) = self.jobs.slot(job)
            && JobState::from_word(slot.state.load(Ordering::Acquire)).is_over()
        {
            slot.keep_outcome(job, Box::new(envelope.duplicate()));
        }
    }

    /// Sets the code of the failure of `envelope` on its place, in one atomic word: read by
    /// `job.status` without a lock.
    fn keep_job_error(&self, slot: &JobSlot, envelope: &Envelope) {
        let rank = envelope
            .error_code()
            .map_or(crate::record::NO_CODE, |code| self.code_rank(code));
        slot.error_rank.store(rank, Ordering::Release);
    }

    /// The code of the failure of an ended job, read without a lock.
    fn job_error(&self, id: JobId) -> Option<t3dd_base::ErrorCode> {
        let rank = self.jobs.slot(id)?.error_rank.load(Ordering::Acquire);
        self.error_codes.get(usize::try_from(rank).ok()?).copied()
    }

    /// Whether the final envelope of `job` is kept.
    pub(crate) fn has_job_outcome(&self, job: JobId) -> bool {
        self.jobs
            .slot(job)
            .is_some_and(|slot| slot.has_outcome(job))
    }

    /// The final envelope of a finished job, for `job.wait` and `job.status`: read under its
    /// lock, on the caller's thread only, never in a frame (a batch never holds a command
    /// played at once).
    pub(crate) fn job_outcome(&self, id: JobId) -> Option<Envelope> {
        let slot = self.jobs.slot(id)?;
        let outcome = slot.outcome.lock().ok()?;
        outcome
            .as_ref()
            .filter(|(kept, _)| *kept == id)
            .map(|(_, envelope)| envelope.duplicate())
    }

    /// Whether the client of `source` started the job `id` itself. Its session alone tells: several
    /// clients may share one connection (the server of HTTP of the tool), and one client may come
    /// back on another.
    pub(crate) fn started_by(&self, id: JobId, source: &crate::endpoint::CallSource) -> bool {
        let client = crate::consent::client_word(source);
        client != 0
            && self
                .jobs
                .slot(id)
                .is_some_and(|slot| slot.client.load(Ordering::Acquire) == client)
    }

    /// Asks a job to stop: `true` when it was still running, `false` when it had ended. Its
    /// runner is told (`BackgroundRunner::cancelled`) once the cancel is written, for a job
    /// the runner holds only: a job kept aside here goes back to the runner instead.
    pub fn cancel_job(&self, id: JobId) -> Result<bool, CommandError> {
        let slot = self.jobs.slot(id).ok_or_else(unknown_job)?;
        let state = JobState::from_word(slot.state.load(Ordering::Acquire));
        if state.is_over() || state == JobState::Finishing {
            return Ok(false);
        }
        slot.cancel.store(true, Ordering::Release);
        // Closes the cancel against the keeping of a pause (`park`): the flag written, then
        // the task looked for; one of the two sees the other.
        fence(Ordering::SeqCst);
        // A job that waits for the answer of a provider outside the host: the cancel goes to its
        // transport, which answers it (skipped before it left, its tree stopped in flight), and
        // that answer ends the job (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
        #[cfg(feature = "federation")]
        if self.cancel_provider_call(id) {
            return Ok(true);
        }
        // A job parked goes back to the runner: its own last step ends it, its storage
        // through its log; nothing touches the storage on this thread.
        if let Some(task) = slot.parked.pop() {
            slot.state
                .store(JobState::Running.byte(), Ordering::Release);
            self.spawn_or_fail(slot, task);
        } else if let Some(runner) = self.runner.get() {
            // A job its runner holds aside (paused for energy) is reached through the runner.
            runner.cancelled(id);
        }
        Ok(true)
    }

    /// Pauses a job declared resumable: the step answers and the scheduler does not take it
    /// again.
    pub fn pause_job(&self, id: JobId) -> Result<JobState, CommandError> {
        let slot = self.jobs.slot(id).ok_or_else(unknown_job)?;
        let decl = self.decl(crate::decl::CommandId(slot.command.load(Ordering::Acquire)));
        if decl.is_none_or(|decl| decl.resumable == crate::decl::Resumable::None) {
            return Err(built(
                codes::INVALID_STATE,
                "this job does not pause".to_owned(),
            ));
        }
        let state = JobState::from_word(slot.state.load(Ordering::Acquire));
        if state.is_over() {
            return Err(built(codes::INVALID_STATE, "this job is over".to_owned()));
        }
        slot.pause.store(true, Ordering::Release);
        Ok(JobState::from_word(slot.state.load(Ordering::Acquire)))
    }

    /// Resumes a paused job: `job.resumed` when it had paused.
    pub fn resume_job(&self, id: JobId) -> Result<JobState, CommandError> {
        let slot = self.jobs.slot(id).ok_or_else(unknown_job)?;
        slot.pause.store(false, Ordering::Release);
        // Closes the resume against the keeping of a pause (`park`): the flag written, then
        // the task looked for; one of the two sees the other.
        fence(Ordering::SeqCst);
        if let Some(task) = slot.parked.pop() {
            self.resumed(slot, &task.control);
            self.spawn_or_fail(slot, task);
        }
        Ok(JobState::from_word(slot.state.load(Ordering::Acquire)))
    }

    /// A job paused runs again: its state goes from `Paused` to `Running` by one atomic
    /// operation, and `job.resumed` is said only by the one that changed it. Read first: at
    /// almost every step the job runs, and nothing is written.
    fn resumed(&self, slot: &JobSlot, control: &JobControl) {
        // Who writes this state between `Paused` and `Running`: only the one that holds the
        // task (a step, `park`, `resume_job`, `cancel_job`, each once the task is out of
        // `parked` or handed by the runner), and that hand over orders what the last holder
        // wrote before this read: `Relaxed` sees it. Who reads it without the task
        // (`job_info`, `pause_job`, `cancel_job`, with `Acquire`): `Release` on the change
        // gives them what was written before it. A failed exchange uses nothing it read:
        // `Relaxed`.
        if slot.state.load(Ordering::Relaxed) == JobState::Paused.byte()
            && slot
                .state
                .compare_exchange(
                    JobState::Paused.byte(),
                    JobState::Running.byte(),
                    Ordering::Release,
                    Ordering::Relaxed,
                )
                .is_ok()
        {
            self.job_paused_or_resumed(CoreTopic::JobResumed, control);
        }
    }

    /// `job.paused {job}` or `job.resumed {job}`, under the call that started the job, on
    /// its track: one atomic read when nobody listens.
    fn job_paused_or_resumed(&self, topic: CoreTopic, control: &JobControl) {
        self.emit_core(
            topic,
            control.track,
            TickIndex(0),
            control.invocation,
            [control.id.raw().to_word()],
        );
    }

    /// The path of the checkpoint of the job `id` born at `born`: in the folder of this
    /// registry, in that of its command, named by its birth, then by the job.
    fn checkpoint_path(&self, id: JobId, born: i64) -> Result<StoragePath, CommandError> {
        let command = self
            .jobs
            .slot(id)
            .and_then(|slot| {
                self.decl(crate::decl::CommandId(slot.command.load(Ordering::Acquire)))
            })
            .ok_or_else(unknown_job)?;
        let name = format!(
            "{}/{}/{born:0width$x}-{id}{CHECKPOINT_SUFFIX}",
            self.checkpoint_token,
            command.name,
            width = WORD_DIGITS,
        );
        StoragePath::new(StorageRoot::Checkpoint, &name)
            .ok_or_else(|| built(codes::INVALID_ARGUMENTS, name))
    }

    /// Claims `path` for a resume of this registry, in one hold of the table: its folder
    /// its own, adopted already, or adopted now (its lock taken, free: its registry is
    /// gone), and the point marked. Never a folder given back between its adoption and the
    /// mark. `busy` when the folder's registry lives, when the point is of a job of this
    /// registry that lives, or when another call of this registry holds it.
    pub(crate) fn claim_for_resume(&self, path: &StoragePath) -> Result<(), CommandError> {
        let busy = |why: &str| built(codes::BUSY, why.to_owned());
        let token = folder_token(path);
        let mut folders = self
            .checkpoint_folders
            .lock()
            .map_err(|_| crate::gate::internal())?;
        if folders.holds(path) {
            return Err(busy(
                "another call of this registry resumes this checkpoint, or it could not be erased once resumed",
            ));
        }
        if token == self.checkpoint_token {
            if self.checkpoint_of_living_job(path) {
                return Err(busy("the job of this checkpoint still runs"));
            }
        } else if folders.adopted(&token).is_none() {
            let Some(lock) = self
                .storage()
                .try_lock(&folder_lock_path(&token)?)
                .map_err(persist::io)?
            else {
                return Err(busy(
                    "the registry that wrote this checkpoint still runs; it resumes its own",
                ));
            };
            folders.adopted.push(Adopted {
                token,
                lock: Some(lock),
                giving_back: false,
            });
        }
        #[cfg(test)]
        if let Some(hook) = &folders.between_adoption_and_mark {
            hook();
        }
        folders.resuming.push(path.clone());
        Ok(())
    }

    /// The lock of the adopted folder `token`, taken to give the folder back: by the call whose
    /// giving back of it waits (`owner`), always; by any other, once no checkpoint of it is
    /// held by this registry and no call gives it back already. `None` otherwise (or not
    /// adopted). The folder stays in the table until its lock is let go.
    pub(crate) fn adoption_to_give_back<'r>(
        &'r self,
        token: &'r str,
        owner: bool,
    ) -> Option<Leaving<'r>> {
        // A table poisoned by a panic elsewhere still gives the folder back.
        let mut folders = self.checkpoint_folders.locked();
        if !owner && folders.holds_any_of(token) {
            return None;
        }
        let lock = folders
            .adopted(token)
            .filter(|adopted| adopted.giving_back == owner)?
            .lock
            .take()?;
        Some(Leaving {
            registry: self,
            token,
            lock: Some(lock),
        })
    }

    /// The end of a giving back: the lock goes, unless a checkpoint of the folder was
    /// marked meanwhile; then it stays adopted, for that call.
    fn end_adoption(&self, token: &str, lock: persist::StorageLock) {
        let mut folders = self.checkpoint_folders.locked();
        if folders.holds_any_of(token) {
            if let Some(adopted) = folders.adopted(token) {
                adopted.lock = Some(lock);
                adopted.giving_back = false;
            }
        } else {
            folders.adopted.retain(|adopted| adopted.token != token);
            // Under the table: a claim that finds the folder no longer adopted finds it free.
            drop(lock);
        }
    }

    /// Gives back, in memory only (the end of a call that failed), the adopted folder
    /// `token` of the point it marked and the folder `giving_back` whose giving back by it
    /// waited: their locks go, unless another call holds a point of them; their files stay.
    pub(crate) fn leave_adopted(&self, token: Option<&str>, giving_back: Option<&str>) {
        if let Some(token) = token {
            drop(self.adoption_to_give_back(token, false));
        }
        if let Some(owned) = giving_back {
            drop(self.adoption_to_give_back(owned, true));
        }
    }

    /// Gives an adopted folder back at the end of a resume: when it holds no checkpoint at
    /// all, whatever the command, it goes, its temporaries first and its lock file last,
    /// erased while the lock is held; then the lock goes. Waiting on the storage, the folder
    /// stays adopted, its giving back the call's (`giving_back`, its token) for its next
    /// run, which takes it again whatever the table says meanwhile: the same operations.
    fn give_adopted_back(
        &self,
        files: &mut StorageCalls<'_>,
        token: &str,
        giving_back: &mut Option<String>,
    ) -> Result<(), CommandError> {
        if token == self.checkpoint_token {
            return Ok(());
        }
        let owner = giving_back.as_deref() == Some(token);
        let Some(leaving) = self.adoption_to_give_back(token, owner) else {
            return Ok(());
        };
        match self.erase_folder_if_empty(files, token) {
            Err(error) if error.code() == codes::STORAGE_WAITING => {
                *giving_back = Some(token.to_owned());
                leaving.wait();
                Err(error)
            }
            other => {
                *giving_back = None;
                drop(leaving);
                other.map(|_| ())
            }
        }
    }

    /// What the folder `token` holds: the files at its top, then those of each of its
    /// folders, read until a checkpoint is met.
    fn folder_contents(
        &self,
        files: &mut StorageCalls<'_>,
        token: &str,
    ) -> Result<FolderContents, CommandError> {
        let folder = StoragePath::new(StorageRoot::Checkpoint, token)
            .ok_or_else(|| built(codes::INVALID_ARGUMENTS, token.to_owned()))?;
        let mut contents = FolderContents {
            points: false,
            folders: Vec::new(),
            others: Vec::new(),
        };
        let top = files.list(&folder).map_err(persist::io)?;
        if contents.take_files(&folder, top) {
            return Ok(contents);
        }
        for command in files.list_folders(&folder).map_err(persist::io)? {
            let Some(inner) = folder.join(&command) else {
                continue;
            };
            let names = files.list(&inner).map_err(persist::io)?;
            if contents.take_files(&inner, names) {
                return Ok(contents);
            }
            contents.folders.push(inner);
        }
        contents.folders.push(folder);
        Ok(contents)
    }

    /// Erases the folder `token` when it holds no checkpoint at all, whatever the command:
    /// the temporaries of writes cut halfway, then its empty folders, then its lock file.
    /// Its lock is held by the caller. A file of another kind keeps the folder and its lock
    /// file, for a later harvest.
    fn erase_folder_if_empty(
        &self,
        files: &mut StorageCalls<'_>,
        token: &str,
    ) -> Result<FolderErased, CommandError> {
        let contents = self.folder_contents(files, token)?;
        if contents.points {
            return Ok(FolderErased::HoldsPoints);
        }
        let (mut kept, mut failed) = (false, false);
        for file in &contents.others {
            if !persist::is_temporary(file.file_name()) {
                kept = true;
                continue;
            }
            match files.remove(file) {
                Err(error) if error.waiting => return Err(persist::io(error)),
                Err(error) if !error.not_found => failed = true,
                _ => {}
            }
        }
        for folder in &contents.folders {
            match files.remove_folder(folder) {
                Err(error) if error.waiting => return Err(persist::io(error)),
                // A folder that keeps a file of another kind does not go: said already.
                Err(error) if !error.not_found && !kept => failed = true,
                _ => {}
            }
        }
        if kept {
            return Ok(FolderErased::Kept);
        }
        if failed {
            return Ok(FolderErased::Unfinished);
        }
        match files.remove(&folder_lock_path(token)?) {
            Err(error) if !error.not_found => Err(persist::io(error)),
            _ => Ok(FolderErased::Erased),
        }
    }

    /// Harvests what registries gone left at the root of the checkpoints (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1): the folder of each lock file of another registry is read first, without its
    /// lock; seen with checkpoints, it is remembered and left; seen without, its lock is
    /// taken, it is read again under it and erased, its lock file last. A free file made
    /// aside at a freeze is erased under its lock. Best effort: what fails now is left to
    /// the next harvest; only a wait on the storage stops it, every lock given back then.
    /// `choices` keeps what a run chose for the runs again of its step.
    fn harvest(
        &self,
        files: &mut StorageCalls<'_>,
        choices: &mut HarvestChoices,
    ) -> Result<(), CommandError> {
        let root = folder_lock_path(&self.checkpoint_token)?.folder();
        let names = match files.list(&root) {
            Err(error) if error.waiting => return Err(persist::io(error)),
            Err(_) => return Ok(()),
            Ok(names) => names,
        };
        let visits = choices
            .visits
            .get_or_insert_with(|| self.harvest_visits(&names));
        for visit in visits.iter_mut() {
            let Some(path) = root.join(&visit.name) else {
                continue;
            };
            if let Some(token) = visit.name.strip_suffix(FOLDER_LOCK_SUFFIX) {
                self.harvest_folder(files, token, &path, &mut visit.locked)?;
            } else if let HarvestLock::Taken(_lock) = self.harvest_lock(&path, &mut visit.locked)
                && let Err(error) = files.remove(&path)
                && error.waiting
            {
                return Err(persist::io(error));
            }
        }
        Ok(())
    }

    /// The files at the root a harvest visits, chosen once: the lock files of the folders
    /// of other registries, none adopted by this one nor retained; the files made aside at a
    /// freeze.
    fn harvest_visits(&self, names: &[String]) -> Vec<Visit> {
        let folders = self.checkpoint_folders.locked();
        names
            .iter()
            .filter(|name| match name.strip_suffix(FOLDER_LOCK_SUFFIX) {
                Some(token) => {
                    token != self.checkpoint_token
                        && token_number(token)
                            .is_some_and(|number| folders.retained.binary_search(&number).is_err())
                        && !folders.adopted.iter().any(|adopted| adopted.token == token)
                }
                None => name.ends_with(FOLDER_ASIDE_SUFFIX) && name.contains(FOLDER_LOCK_SUFFIX),
            })
            .map(|name| Visit {
                name: name.clone(),
                locked: None,
            })
            .collect()
    }

    /// Harvests the folder `token`, whose lock file is `lock_path`: read without its lock;
    /// with checkpoints, retained and left; without, its lock taken, read again under it,
    /// erased. Its lock found held (its registry lives) or the folder kept for a file of
    /// another kind, it is retained; a try of its lock or an erasing that fails is not, and
    /// the next harvest tries again.
    fn harvest_folder(
        &self,
        files: &mut StorageCalls<'_>,
        token: &str,
        lock_path: &StoragePath,
        locked: &mut Option<LockTry>,
    ) -> Result<(), CommandError> {
        match self.folder_contents(files, token) {
            Err(error) if error.code() == codes::STORAGE_WAITING => return Err(error),
            Err(_) => return Ok(()),
            Ok(contents) if contents.points => {
                self.retain_folder(token);
                return Ok(());
            }
            Ok(_) => {}
        }
        let _lock = match self.harvest_lock(lock_path, locked) {
            HarvestLock::Taken(lock) => lock,
            HarvestLock::Held => {
                self.retain_folder(token);
                return Ok(());
            }
            HarvestLock::Failed => return Ok(()),
        };
        // Written meanwhile by its registry, then gone, or kept: retained, left.
        match self.erase_folder_if_empty(files, token) {
            Err(error) if error.code() == codes::STORAGE_WAITING => Err(error),
            Ok(FolderErased::HoldsPoints | FolderErased::Kept) => {
                self.retain_folder(token);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The lock of `path` for a harvest: tried at the first run that reaches it, what it
    /// found kept for the runs again of its step; held or failed, the file is left. Taken
    /// once, its registry is gone, and the harvest goes on at each run, under the lock while
    /// it is free again (none is held across a wait on the storage).
    fn harvest_lock(&self, path: &StoragePath, locked: &mut Option<LockTry>) -> HarvestLock {
        match *locked {
            Some(LockTry::Held) => HarvestLock::Held,
            Some(LockTry::Failed) => HarvestLock::Failed,
            Some(LockTry::Taken) => {
                HarvestLock::Taken(self.storage().try_lock(path).ok().flatten())
            }
            None => {
                let (found, lock) = match self.storage().try_lock(path) {
                    Ok(Some(lock)) => (LockTry::Taken, HarvestLock::Taken(Some(lock))),
                    Ok(None) => (LockTry::Held, HarvestLock::Held),
                    Err(_) => (LockTry::Failed, HarvestLock::Failed),
                };
                *locked = Some(found);
                lock
            }
        }
    }

    /// Retains the folder `token`: the housekeeping of this registry visits it no more.
    fn retain_folder(&self, token: &str) {
        let Some(number) = token_number(token) else {
            return;
        };
        let mut folders = self.checkpoint_folders.locked();
        if let Err(rank) = folders.retained.binary_search(&number) {
            folders.retained.insert(rank, number);
        }
    }

    /// Harvests at the freeze, at once: what the storage cannot do now is left to the next. A
    /// storage that answers later is asked nothing here: the services of the lots take its
    /// answers (`harvest_later`).
    pub(crate) fn harvest_at_freeze(&self) {
        if !self.storage().answers_at_once() {
            self.opening_harvest.due.store(true, Ordering::Release);
            return;
        }
        let mut files = StorageCalls::immediate(self.storage());
        let _left = self.harvest(&mut files, &mut HarvestChoices::default());
    }

    /// The harvest of the opening of this registry on a storage that answers later, one run at
    /// each service until it ends: begun at the first, taken up once the answer it waits on came.
    /// It erases what the registries gone left there, whose end asks nothing of such a storage
    /// (`close_checkpoint_folder`). Never blocks; one atomic read once it ended, or on a storage
    /// that answers at once.
    fn harvest_later(&self) {
        let opening = &self.opening_harvest;
        if !opening.due.load(Ordering::Acquire) {
            return;
        }
        // Another thread runs it: that one goes on.
        let Ok(mut run) = opening.run.try_lock() else {
            return;
        };
        if !opening.due.load(Ordering::Acquire) {
            return;
        }
        let (log, choices) = &mut **run.get_or_insert_with(|| {
            Box::new((
                persist::StorageLog::new(persist::StorageWake::REGISTRY),
                HarvestChoices::default(),
            ))
        });
        log.rewind();
        let left = self.harvest(&mut StorageCalls::new(self.storage(), log), choices);
        if left.is_err_and(|error| error.code() == codes::STORAGE_WAITING) {
            return;
        }
        *run = None;
        opening.due.store(false, Ordering::Release);
    }

    /// The end of a registry: its folder with no checkpoint goes, its lock file erased
    /// while held; then its lock goes. At once: what the storage cannot do now is left to
    /// a later harvest. A storage that answers later is asked nothing: nobody would be there to
    /// take its answer, and a point whose write is still under way there would be left in a
    /// folder without its lock file, which no harvest and no resume visits. The next registry
    /// opened on it harvests the folder (`harvest_later`).
    pub(crate) fn close_checkpoint_folder(&self) {
        let own = self.checkpoint_folders.locked().own.take();
        let Some(lock) = own else {
            return;
        };
        if self.storage().answers_at_once() {
            let mut files = StorageCalls::immediate(self.storage());
            let _left = self.erase_folder_if_empty(&mut files, &self.checkpoint_token);
        }
        drop(lock);
    }

    /// For the tests: whether a call of this registry holds the point `path`.
    #[cfg(test)]
    pub(crate) fn holds_point(&self, path: &StoragePath) -> bool {
        self.checkpoint_folders
            .lock()
            .is_ok_and(|folders| folders.holds(path))
    }

    /// Gives the mark of a resume back.
    pub(crate) fn unmark_resuming(&self, path: &StoragePath) {
        if let Ok(mut folders) = self.checkpoint_folders.lock() {
            folders.resuming.retain(|marked| marked != path);
        }
    }

    /// For the tests: marks `path` as a point resumed that could not be erased.
    #[cfg(test)]
    pub(crate) fn mark_point_unerased(&self, path: &StoragePath) {
        self.mark_unerased(path);
    }

    /// A point resumed that could not be erased: marked for the life of the registry.
    fn mark_unerased(&self, path: &StoragePath) {
        if let Ok(mut folders) = self.checkpoint_folders.lock() {
            folders.resuming.retain(|marked| marked != path);
            folders.unerased.push(path.clone());
        }
    }

    /// Whether the point `path` of this registry's folder is the point of one of its jobs
    /// that lives.
    fn checkpoint_of_living_job(&self, path: &StoragePath) -> bool {
        folder_token(path) == self.checkpoint_token
            && checkpoint_job(path.file_name())
                .and_then(|job| self.job_info(job))
                .is_some_and(|info| !info.state.is_over())
    }

    /// Writes a checkpoint of a job: the stage done and the bytes of what it made, in the
    /// folder of this registry; then the housekeeping of the folder of its command.
    pub(crate) fn write_checkpoint(
        &self,
        control: &mut JobControl,
        stage: u32,
        state: &[u8],
    ) -> Result<(), CommandError> {
        let command = self
            .jobs
            .slot(control.id)
            .and_then(|slot| {
                self.decl(crate::decl::CommandId(slot.command.load(Ordering::Acquire)))
            })
            .ok_or_else(unknown_job)?;
        let held = self
            .checkpoint_folders
            .lock()
            .map_err(|_| crate::gate::internal())?
            .own
            .is_some();
        if !held {
            return Err(built(
                codes::IO_FAILED,
                format!(
                    "the folder of checkpoints {} could not be locked at the freeze",
                    self.checkpoint_token
                ),
            ));
        }
        // The birth is drawn once: a step replayed writes the same name.
        let born = *control
            .checkpoint_born
            .get_or_insert_with(|| t3dd_base::UtcClock::now().0.max(0));
        let path = self.checkpoint_path(control.id, born)?;
        let mut bytes = format!(
            "{CHECKPOINT_FORMAT}\ncommand\t{}\ncatalog\t{}\nproject\t{:0width$x}\nstage\t{stage}\nargs\t{}{CHECKPOINT_HEADER_END}",
            command.name,
            // The frozen catalogue of the host: a provider enabled or disabled meanwhile never
            // makes a point of the host stale (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
            self.catalog.fingerprint,
            self.host.project_fingerprint,
            String::from_utf8_lossy(&control.args_json),
            width = WORD_DIGITS,
        )
        .into_bytes();
        bytes.extend_from_slice(state);
        // A point is the state of a job running, not a file of the project: no copy kept,
        // no record, its previous version never read (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1).
        let options = PersistOptions {
            keeps_copies: false,
            ..self.persist_options()
        };
        // Its own from the moment it is written: its last step erases it.
        control.checkpoint = Some(path.clone());
        let mut files = StorageCalls::new(self.storage(), &mut control.storage);
        // Its folder listed once per point, at each run: for the write (its orphan
        // temporaries) and for the housekeeping (its old points).
        let folder = path.folder();
        let names = match files.list(&folder) {
            Err(error) if error.waiting => return Err(persist::io(error)),
            other => other.unwrap_or_default(),
        };
        persist::write_without_copy(
            &mut files,
            &FileWrite {
                path: &path,
                bytes: &bytes,
            },
            &names,
            &options,
        )?;
        // Written and durable, the sync of its folder included: a job resumed may now erase
        // its old point (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1).
        control.point_durable = true;
        // What an earlier run chose is kept until the housekeeping is done; its marks go then.
        let mut kept = control.housekeeping.take().unwrap_or_default();
        match self.keep_house(&mut files, &names, &folder, &path, &mut kept) {
            Err(error) if error.code() == codes::STORAGE_WAITING => {
                control.housekeeping = Some(kept);
                Err(error)
            }
            done => {
                for old in kept.chosen.iter().flatten() {
                    self.unmark_resuming(old);
                }
                done
            }
        }
    }

    /// The housekeeping after the point `path` is written in `folder`, whose files `names`
    /// were listed before it: its old points erased, then a harvest. Each run asks the same
    /// operations, its reads included, which the log answers a run again as it did the
    /// first time; only what was chosen is kept, in `kept`. Best effort: what fails now is
    /// tried again by the next; only a wait on the storage stops it.
    fn keep_house(
        &self,
        files: &mut StorageCalls<'_>,
        names: &[String],
        folder: &StoragePath,
        path: &StoragePath,
        kept: &mut Housekeeping,
    ) -> Result<(), CommandError> {
        if kept.chosen.is_none() {
            kept.chosen = Some(self.choose_old_checkpoints(names, folder, path)?);
        }
        for old in kept.chosen.iter().flatten() {
            if let Err(error) = files.remove(old)
                && error.waiting
            {
                return Err(persist::io(error));
            }
        }
        self.harvest(files, &mut kept.harvest)
    }

    /// The housekeeping of the folder of a command, in the folder of this registry, after
    /// `path` is written, among the files `names` of `folder`: at most
    /// `job.checkpoint_kept` points, the oldest going first; never one a resume holds nor
    /// one of a job that lives. Chosen and marked under the lock a resume marks under: a
    /// point a resume holds is never chosen, a point chosen is never resumed.
    fn choose_old_checkpoints(
        &self,
        names: &[String],
        folder: &StoragePath,
        path: &StoragePath,
    ) -> Result<Vec<StoragePath>, CommandError> {
        let kept = usize::try_from(LiveSettings::get(&self.live.job_checkpoint_kept))
            .unwrap_or(usize::MAX);
        // Made and sorted out of the lock: only the count and the marks are under it.
        let mut names: Vec<StoragePath> = names
            .iter()
            .filter(|name| name.ends_with(CHECKPOINT_SUFFIX) && *name != path.file_name())
            .filter_map(|name| folder.join(name))
            .filter(|old| !self.checkpoint_of_living_job(old))
            .collect();
        // Oldest first: the names begin with their birth.
        names.sort_unstable_by(|first, second| first.file_name().cmp(second.file_name()));
        let mut folders = self
            .checkpoint_folders
            .lock()
            .map_err(|_| crate::gate::internal())?;
        // A point a resume holds (the old point of a job resumed, kept until its first point
        // of its own is written, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1) and a point that could not be erased are out
        // of the count, under the same lock as the marks: neither is ever chosen, and neither
        // ever makes another job's point, resumable, go in its place.
        names.retain(|old| !folders.holds(old));
        let extra = (names.len() + 1).saturating_sub(kept);
        let chosen: Vec<StoragePath> = names.into_iter().take(extra).collect();
        folders.resuming.extend(chosen.iter().cloned());
        Ok(chosen)
    }

    /// The checkpoints of the folder `token`, by command, with their paths.
    fn checkpoints_of(
        &self,
        files: &mut StorageReads<'_>,
        token: &str,
    ) -> Result<Vec<StoragePath>, CommandError> {
        let mut found = Vec::new();
        for decl in self.decls() {
            if decl.resumable != crate::decl::Resumable::Checkpoint {
                continue;
            }
            let Some(folder) =
                StoragePath::new(StorageRoot::Checkpoint, &format!("{token}/{}", decl.name))
            else {
                continue;
            };
            let names = files.list(&folder).map_err(persist::io)?;
            found.extend(
                names
                    .iter()
                    .filter(|name| name.ends_with(CHECKPOINT_SUFFIX))
                    .filter_map(|name| folder.join(name)),
            );
        }
        Ok(found)
    }

    /// The checkpoints this registry may resume, with whether each is stale: those of its
    /// folder, of those it adopted and of those whose lock is free. A reading only: no folder adopted,
    /// nothing erased; none held by this registry nor of one of its jobs that lives.
    pub fn checkpoints(
        &self,
        files: &mut StorageReads<'_>,
    ) -> Result<Vec<Checkpoint>, CommandError> {
        let root = folder_lock_path(&self.checkpoint_token)?.folder();
        let mut tokens = vec![self.checkpoint_token.clone()];
        for name in files.list(&root).map_err(persist::io)? {
            let Some(token) = name.strip_suffix(FOLDER_LOCK_SUFFIX) else {
                continue;
            };
            if token == self.checkpoint_token || !is_folder_token(token) {
                continue;
            }
            // Adopted by this registry, or free now: its registry is gone. Given back at once,
            // under the table: a claim of this registry never finds it held by this reading.
            let mut folders = self.checkpoint_folders.locked();
            if folders.adopted(token).is_some()
                || self
                    .storage()
                    .try_lock(&folder_lock_path(token)?)
                    .map_err(persist::io)?
                    .is_some()
            {
                tokens.push(token.to_owned());
            }
        }
        let mut found = Vec::new();
        for token in tokens {
            for path in self.checkpoints_of(files, &token)? {
                let held = self
                    .checkpoint_folders
                    .lock()
                    .is_ok_and(|folders| folders.holds(&path));
                if held || self.checkpoint_of_living_job(&path) {
                    continue;
                }
                // Gone since it was listed (resumed, erased): skipped.
                let bytes = match files.read(&path) {
                    Err(error) if error.not_found => continue,
                    other => other.map_err(persist::io)?,
                };
                if let Some((checkpoint, _, _)) = self.parse_checkpoint(&path, bytes) {
                    found.push(checkpoint);
                }
            }
        }
        Ok(found)
    }

    /// A checkpoint read: what it says, its arguments and its state.
    fn parse_checkpoint(
        &self,
        path: &StoragePath,
        mut bytes: Vec<u8>,
    ) -> Option<(Checkpoint, String, Vec<u8>)> {
        let split = bytes
            .windows(CHECKPOINT_HEADER_END.len())
            .position(|pair| pair == CHECKPOINT_HEADER_END.as_bytes())?;
        let header = String::from_utf8_lossy(&bytes[..split]);
        let mut lines = header.lines();
        if lines.next() != Some(CHECKPOINT_FORMAT) {
            return None;
        }
        let mut field = |key: &str| {
            lines
                .next()
                .and_then(|line| line.strip_prefix(key))
                .and_then(|rest| rest.strip_prefix('\t'))
                .map(str::to_owned)
        };
        let (Some(command), Some(catalog), Some(project), Some(stage), Some(args)) = (
            field("command"),
            field("catalog"),
            field("project"),
            field("stage"),
            field("args"),
        ) else {
            return None;
        };
        // Another catalogue, or another project: the state is not this one's.
        let stale = catalog != self.catalog.fingerprint.to_string()
            || project
                != format!(
                    "{:0width$x}",
                    self.host.project_fingerprint,
                    width = WORD_DIGITS
                );
        // What follows the header is the state: kept in place, never copied.
        bytes.drain(..split + CHECKPOINT_HEADER_END.len());
        Some((
            Checkpoint {
                path: path.clone(),
                command,
                stage: stage.parse().unwrap_or(0),
                stale,
            },
            args,
            bytes,
        ))
    }

    /// The path of a checkpoint asked of `job.resume`: `<token>/<command>/<name>.ckpt`, its
    /// token 32 hexadecimal digits, its command one of this registry that writes
    /// checkpoints; refused before any file otherwise. With it, that command: the job of the
    /// call runs on its band from its first step.
    pub(crate) fn checkpoint_asked(
        &self,
        text: &str,
    ) -> Result<(StoragePath, &'static CommandDecl), CommandError> {
        let refused = || {
            built(
                codes::INVALID_ARGUMENTS,
                format!("not a checkpoint: {text}; expected <token>/<command>/<name>.ckpt"),
            )
        };
        let mut parts = text.split('/');
        let (Some(token), Some(command), Some(name), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(refused());
        };
        let Some(asked) = self
            .find(command)
            .and_then(|id| self.decl(id))
            .filter(|decl| decl.resumable == crate::decl::Resumable::Checkpoint)
        else {
            return Err(refused());
        };
        if !is_folder_token(token)
            || name.len() <= CHECKPOINT_SUFFIX.len()
            || !name.ends_with(CHECKPOINT_SUFFIX)
        {
            return Err(refused());
        }
        let path = StoragePath::new(StorageRoot::Checkpoint, text).ok_or_else(refused)?;
        Ok((path, asked))
    }

    /// Reads a checkpoint to resume a job from it after a relaunch (the life of a checkpoint,
    /// above), in the job of the call `job.resume`: the folder must be this registry's, or
    /// one of a registry gone that this resume adopts (held: `busy`); the point is marked in
    /// the table (one at a time: `busy`), then read, and its arguments written in JSON. What
    /// the job takes up is left in the case, `ResumeStep::Ready`: the job of the call becomes
    /// the job resumed once its step is over (`take_up_resumed`), and erases the point once
    /// its command wrote its first point of its own, or at its end. Nothing is reserved,
    /// started nor erased here. Refused,
    /// stale, unreadable or of another command, the job ends in failure, its end gives the
    /// mark back and the file never moved; a death leaves the point. A run again after a wait
    /// on the storage claims nothing again: the mark is in the case already.
    pub(crate) fn resume_checkpoint(
        &self,
        files: &mut StorageCalls<'_>,
        path: StoragePath,
        spawned: &mut crate::envelope::SpawnedCall,
    ) -> Result<(), CommandError> {
        if spawned.marked.as_ref() != Some(&path) {
            self.claim_for_resume(&path)?;
            spawned.marked = Some(path.clone());
        }
        // The job resumed is the caller's (its origin, its author, its scopes), under the
        // invocation drawn for it; boxed only once the point is read, never on a wait.
        let mut envelope = Envelope::new(
            spawned.invocation,
            TrackId::MAIN,
            spawned.origin,
            spawned.author,
        );
        envelope.grants = spawned.grants;
        let (decl, stage, state) =
            self.ready_to_resume(files, &path, spawned.asked, &mut envelope)?;
        #[cfg(test)]
        self.jobs.panic_if_chosen(ResumePanic::AfterRead);
        // Written while the mark is held where the resume stands: the code of the command's
        // type may panic, and the end of the job then gives the mark back.
        let args_json = self.checkpoint_args(&envelope, decl);
        spawned.resume =
            crate::envelope::ResumeStep::Ready(Box::new(crate::envelope::ResumedJob {
                decl,
                stage,
                state,
                args_json,
                envelope: Box::new(envelope),
                path,
            }));
        Ok(())
    }

    /// A checkpoint read: its command, its stage and its state, its envelope filled; its
    /// own reason when it cannot resume (stale, unreadable, of another command than the one
    /// its path names).
    fn ready_to_resume(
        &self,
        files: &mut StorageCalls<'_>,
        path: &StoragePath,
        asked: &CommandDecl,
        envelope: &mut Envelope,
    ) -> Result<(&'static CommandDecl, u32, Vec<u8>), CommandError> {
        let whole = match files.read(path) {
            Err(error) if error.not_found => {
                return Err(built(codes::NOT_FOUND, format!("no checkpoint at {path}")));
            }
            other => other.map_err(persist::io)?,
        };
        let (checkpoint, args, state) = self.parse_checkpoint(path, whole).ok_or_else(|| {
            built(
                codes::INVALID_ARGUMENTS,
                format!("the checkpoint at {path} cannot be read"),
            )
        })?;
        // A point the catalogue no longer reads says so first, whatever its command.
        if checkpoint.stale {
            return Err(CommandError::new(
                codes::CHECKPOINT_STALE,
                t3dd_base::message!("the catalogue changed since this checkpoint: it cannot resume"; hint_command = "job.list"),
            ));
        }
        // The command its path names (`asked`) gave the band of the job: a point moved or
        // retouched never runs on the band of another command.
        if checkpoint.command != asked.name {
            return Err(built(
                codes::INVALID_ARGUMENTS,
                format!(
                    "the checkpoint at {path} is of the command {}, not of the command its path names",
                    checkpoint.command
                ),
            ));
        }
        let id = self
            .find(&checkpoint.command)
            .ok_or_else(|| self.unknown(&checkpoint.command))?;
        let decl = self
            .decl(id)
            .ok_or_else(|| self.unknown(&checkpoint.command))?;
        envelope.command = Some(id);
        envelope.args = Some(self.read_registered_args(decl, &args)?);
        envelope.result = Some((decl
            .result
            .default_value
            .ok_or_else(crate::gate::internal)?)());
        Ok((decl, checkpoint.stage, state))
    }

    /// The way of syncing the files a command writes (`persist.sync`), as it is in force.
    pub fn persist_sync(&self) -> PersistSync {
        self.live.persist_sync()
    }

    /// The options of a `persist` write, from the settings.
    pub(crate) fn persist_options(&self) -> PersistOptions {
        PersistOptions {
            sync: self.persist_sync(),
            backups_kept: LiveSettings::get(&self.live.persist_backups_kept),
            keeps_copies: true,
            cut: None,
        }
    }

    /// Writes files the one way a command does.
    pub(crate) fn replace_files(
        &self,
        calls: &mut StorageCalls<'_>,
        files: &[FileWrite<'_>],
    ) -> Result<persist::WrittenFiles, CommandError> {
        persist::replace_files(calls, files, &self.persist_options())
    }

    /// Removes files the one way a command does, their last versions kept.
    pub(crate) fn remove_files(
        &self,
        calls: &mut StorageCalls<'_>,
        paths: &[&persist::StoragePath],
    ) -> Result<persist::RemovedFiles, CommandError> {
        persist::remove_files(calls, paths, &self.persist_options())
    }

    /// Collects the operations of storage that ended and takes their jobs again: what the
    /// host calls when the backend wakes it (and the service lot at each pass). Deposits again
    /// the marks of the end of replays a full queue refused. Never blocks. The number of jobs
    /// taken again.
    pub fn service_storage(&self) -> usize {
        self.service_refused();
        self.deposit_owed_marks();
        self.harvest_later();
        let mut taken = 0;
        self.storage().woken(&mut |wake| {
            if let Some(id) = RawHandle::from_word(wake.0).map(JobId::from_raw)
                && self.wake_job_for_storage(id)
            {
                taken += 1;
            }
        });
        taken
    }

    /// Puts `job` asleep until the step `tick` of `track`: woken at the boundary of the lot that
    /// opens that step, or of any lot after it, never at a lot without a step before it;
    /// a sleep whose lowering of the step of the track (`TrackInbound::sleepers_due`) comes
    /// after the read of that step by the boundary of `tick` is woken at the next. Never
    /// refused, never a wake at once: a place of job has one arrival at most in the queue of
    /// a track (`TrackInbound::sleepers_listed`), so that this queue never lacks room. Called
    /// by the job of the place, off a frame.
    ///
    /// Its state is written first, the track then the step; then the bit of its place in the
    /// track, raised: when it was down, the place is deposited in the arrivals of the track;
    /// then, deposited or not, the step of the track lowered. On a track not born yet, the
    /// place of the track is looked for again under the lock of the births: found, the same;
    /// otherwise nothing is deposited, and the sweep of the opening of the track
    /// (`open_track`) finds the state of the place.
    pub(crate) fn sleep_until(&self, job: JobId, track: TrackId, tick: TickIndex) {
        let Some(slot) = self.jobs.slot(job) else {
            return;
        };
        slot.asleep_on.store(track.to_raw(), Ordering::SeqCst);
        slot.asleep_until.store(tick.0, Ordering::SeqCst);
        let place = job.raw().index();
        let index = usize::from(track.to_raw());
        if let Some(inbound) = self.tracks.get(index) {
            self.arrive(inbound, place, tick.0);
            return;
        }
        let births = self.track_births.locked();
        if let Some(inbound) = self.tracks.get(index) {
            self.arrive(inbound, place, tick.0);
        }
        drop(births);
    }

    /// The arrival of the place `place` asleep until `due` on the track of `inbound`: its bit
    /// raised, and the place deposited when the bit was down; then the step of the arrivals of
    /// the track lowered to `due`.
    fn arrive(&self, inbound: &crate::registry::TrackInbound, place: u32, due: u64) {
        #[cfg(test)]
        self.at_sleep_point(SleepPoint::StateWritten);
        let listed = inbound
            .sleepers_listed
            .raise(crate::boundary::index_of(place), Ordering::SeqCst);
        #[cfg(test)]
        self.at_sleep_point(SleepPoint::BitRaised);
        if !listed {
            // One arrival at most per place: the queue, of a place per place of job, has room.
            let deposited = inbound.sleepers_arrived.push(place);
            debug_assert!(
                deposited.is_ok(),
                "the arrivals of a track hold every place"
            );
        }
        #[cfg(test)]
        self.at_sleep_point(SleepPoint::Deposited);
        inbound.sleepers_due.fetch_min(due, Ordering::SeqCst);
    }

    /// Runs what a test placed at the points of the sleeps, if it did.
    #[cfg(test)]
    fn at_sleep_point(&self, point: SleepPoint) {
        if let Some(hook) = self.jobs.at_sleep_point.get() {
            hook(self, point);
        }
    }

    /// Wakes the jobs asleep until `tick` of the track of `inbound` (`track`), or before:
    /// what the boundary of a track does, with its heap of sleepers (`sleepers`). Never
    /// allocates, never writes the state of a sleep.
    ///
    /// (1) One read of the step of the arrivals of the track: past `tick`, none is taken.
    /// Otherwise the step is raised to none by an exchange, then each arrival counted is
    /// taken: the bit of its place lowered, then the state of the place read, and its entry
    /// set in the heap at its step (or taken out of the heap when the place sleeps no more,
    /// or sleeps on another track). (2) At every boundary, a look at the top of the heap:
    /// while its step is reached, the entry goes out, and the state of the place is read: a
    /// place asleep on this track until a step reached is woken, its generation read after
    /// its state; asleep until a later step, its entry goes back to the heap at that step;
    /// otherwise it is dropped.
    ///
    /// Why none is lost. Each deposit is followed, on the same thread, by a lowering of the
    /// step of the arrivals, a read-modify-write, and the raise here is an exchange: when the
    /// exchange reads that lowering or a later write, the deposit happens before the count,
    /// which reaches it, the queue being first in, first out. A job that sleeps again while
    /// its arrival waits deposits nothing: it writes its step, then raises its bit; this
    /// boundary lowers the bit, then reads the step, all sequentially consistent: one sees
    /// the other, and the boundary reads the new step or the job deposits again; its own
    /// lowering brings the boundary of the new step. The state of a sleeper nothing woke does
    /// not move: only its job writes it, and that job plays no step and does not end; so its
    /// place keeps its generation, and the boundary of its step reads the state, then the
    /// generation, its own, and wakes it. A place whose job changed between the two reads
    /// gets one wake too many at worst, never a wake lost: nothing here erases a sleep.
    pub(crate) fn wake_due_sleepers(
        &self,
        inbound: &crate::registry::TrackInbound,
        track: TrackId,
        tick: TickIndex,
        sleepers: &mut crate::boundary::SleepHeap,
    ) {
        if inbound.sleepers_due.load(Ordering::SeqCst) <= tick.0 {
            #[cfg(test)]
            self.at_sleep_point(SleepPoint::StepRead);
            inbound.sleepers_due.swap(NO_SLEEPER_DUE, Ordering::SeqCst);
            #[cfg(test)]
            self.at_sleep_point(SleepPoint::StepRaised);
            for _ in 0..inbound.sleepers_arrived.len() {
                #[cfg(test)]
                crate::probe::count(crate::probe::Probe::SleeperArrival);
                let Some(place) = inbound.sleepers_arrived.pop() else {
                    break;
                };
                #[cfg(test)]
                self.at_sleep_point(SleepPoint::ArrivalTaken);
                inbound
                    .sleepers_listed
                    .lower(crate::boundary::index_of(place), Ordering::SeqCst);
                #[cfg(test)]
                self.at_sleep_point(SleepPoint::BitLowered);
                let asleep = self.sleep_of(place, track);
                #[cfg(test)]
                self.at_sleep_point(SleepPoint::StateRead);
                match asleep {
                    Some(due) => sleepers.set(place, due),
                    None => sleepers.remove(place),
                }
                #[cfg(test)]
                self.at_sleep_point(SleepPoint::EntrySet);
            }
        }
        while let Some((due, place)) = sleepers.top()
            && due <= tick.0
        {
            #[cfg(test)]
            crate::probe::count(crate::probe::Probe::SleeperPop);
            sleepers.pop();
            let Some(due) = self.sleep_of(place, track) else {
                continue;
            };
            if due > tick.0 {
                sleepers.set(place, due);
                continue;
            }
            #[cfg(test)]
            if let Some(hook) = self.jobs.between_sleep_and_generation.get() {
                hook(self, place);
            }
            let generation = self
                .jobs
                .slot_at(place)
                .map_or(0, |slot| slot.generation.load(Ordering::SeqCst));
            if let Some(generation) = NonZeroU32::new(generation) {
                self.wake_job(JobId::from_raw(RawHandle::new(place, generation)));
            }
        }
    }

    /// The step the job of the place `place` sleeps until on `track`, read sequentially
    /// consistent, the step then the track; `None` when it sleeps until no step, or on
    /// another track.
    pub(crate) fn sleep_of(&self, place: u32, track: TrackId) -> Option<u64> {
        let slot = self.jobs.slot_at(place)?;
        let due = slot.asleep_until.load(Ordering::SeqCst);
        (due != NO_SLEEPER_DUE && slot.asleep_on.load(Ordering::SeqCst) == track.to_raw())
            .then_some(due)
    }

    /// The boundary of the track of `inbound` read its queue: the jobs whose end found that
    /// queue full, asleep in the list of the track, are woken now that it has room, so that
    /// such an end never waits for a boundary nobody asks for. Nothing asleep for room: one
    /// look at that list, no barrier, no write; the queue still full: nothing more either. A
    /// job asleep until a step (`sleep_until`) is not looked at here: the beginning of the
    /// boundary wakes it. All of them are woken, even when fewer places are left than ends:
    /// waking only as many as there are places would need another proof that no end sleeps
    /// while its queue has room. What it costs, on the path of an overloaded queue only (a
    /// queue full when an end came): nothing when no end sleeps; for each end asleep, at the
    /// end of the boundary, a pop, an exchange and a wake; and on a worker, for each end that
    /// finds the queue full again, one round more (a push refused, its mark, its entry, a
    /// barrier, a look) before it sleeps again, at most one per job asleep and per end of a
    /// boundary.
    ///
    /// Why no end is lost, two tracks at once included. Who adds to the list: the worker of
    /// the job, whose push to the queue failed: it pushes the job to the list, passes a
    /// barrier, then looks at the room of the queue (`post_job_end`). Who takes out of it:
    /// the end of the boundary of this track alone, after its pops of the queue and a look at
    /// the list; never another track, so that while a job is listed the list is never seen
    /// empty for it. Every one of these is an operation of a `BoundedQueue`, all in one
    /// total order between threads (its doc says on what this rests). If the looks of the
    /// boundary (whether the list is empty, then how many entries it walks) miss the job,
    /// they come before the job's push in that order, and the pops before them: the job's
    /// look at the room, after its push, sees the pops, and the job takes itself up; an entry
    /// pushed before the count is among the first it walks, the list being first in, first
    /// out. The queue may be full again at the end: deposits came after the pops, after the
    /// lowering of the mark of the track, and their wake brings a boundary whose end finds the
    /// job. If the look finds the job, the boundary wakes it; a job not kept aside yet finds
    /// that wake as it parks (`park` reads it again). A boundary that took nothing out leaves
    /// the queue full and the job listed: it asks for the next lot, or for room, itself
    /// (`boundary_ended`), and the end of the boundary that follows finds the job.
    ///
    /// At most one entry per job (`JobSlot::room_listed`): a job listed already does not push
    /// again, and passes the same barrier and the same look at the room. Its entry is then in
    /// the list, or out of it in the hands of a boundary that lowers the mark, then wakes
    /// it. The mark, the wake every wake raises (`storage_woken`, by `wake_job`) and its
    /// forgetting (as the job sleeps) are sequentially consistent: if the job reads the mark raised, its forgetting comes
    /// before the lowering, so before the wake, which it cannot erase; if it reads it lowered,
    /// it lists itself again, as a job new to the list does, and the reasoning above holds.
    pub(crate) fn wake_ends_waiting_room(&self, inbound: &crate::registry::TrackInbound) {
        if inbound.ends_waiting_room.is_empty() || inbound.inbound.is_full() {
            return;
        }
        self.wake_every_end_waiting_room(inbound);
    }

    /// Wakes every job listed among the ends waiting for room in the queue of `inbound`, its queue
    /// full or not: at the closing of a track for good, where a woken end finds the track closed
    /// and ends that no track is open, and none may sleep for ever.
    pub(crate) fn wake_every_end_waiting_room(&self, inbound: &crate::registry::TrackInbound) {
        for _ in 0..inbound.ends_waiting_room.len() {
            let Some(job) = inbound.ends_waiting_room.pop() else {
                break;
            };
            // Out of the list: the job may list itself again; a job of a later generation in
            // the same place keeps its own mark.
            if let Some(slot) = self.jobs.slot(job) {
                let generation = job.raw().generation().get();
                let _ = slot.room_listed.compare_exchange(
                    generation,
                    0,
                    Ordering::SeqCst,
                    Ordering::Relaxed,
                );
            }
            self.wake_job(job);
        }
    }

    /// Gives a job taken again to the runner (its callers made sure there is one). Refused,
    /// the job goes to the table of refusals: the service ends it off the frame
    /// (`service_storage`), since a wake may come from a boundary.
    fn spawn_or_fail(&self, slot: &JobSlot, task: JobTask) {
        if self.spawn_or_refuse(slot, task) {
            self.counters.lost_jobs.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Gives a job known as running to the runner. Refused, the job goes to the table of
    /// refusals, which the pass of node S2 ends off the frame (`close_refused`), asked for by the
    /// mark of the global work (`wake_service`; `global_work` sees the table): whether it went
    /// there. Closed on the spot instead (no runner; that table full, which never is): `false`.
    fn spawn_or_refuse(&self, slot: &JobSlot, task: JobTask) -> bool {
        // A job exists only once a runner is set (`start_job`), and a runner is never taken
        // back: the type alone asks for this branch, which never loses a job.
        let Some(runner) = self.runner.get() else {
            let mut task = task;
            task.envelope.fail(Registry::no_runner());
            self.close_off_runner(slot, task, JobState::Failed);
            return false;
        };
        let Err(refused) = runner.spawn(task) else {
            return false;
        };
        if let Err(refused) = self.refused.push(refused) {
            // The table holds a place per job: never full; ended at once if it were.
            let SpawnRefused { task, error } = *refused;
            self.close_refused(slot, task, error);
            return false;
        }
        self.wake_service();
        true
    }

    /// Ends a job the runner refused. A job whose last step had begun ends as it began
    /// (`closing`), whatever the refusal: finished, it stays finished, its points erased as at
    /// any end and its answer its own; failed or cancelled, the same, with its own answer.
    /// Otherwise its caller is told the refusal: refused because the runner stops (the engine
    /// stopping, read from the code of the refusal by the runner, never from a state read
    /// later), it ends as a cancel does and keeps every point, its own and the old one of a
    /// resume, erasing none: the stop of the engine never loses a job it could resume
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1); refused for another reason, it fails.
    fn close_refused(&self, slot: &JobSlot, mut task: JobTask, error: CommandError) {
        if let Some((state, _)) = task.control.closing {
            self.close_off_runner(slot, task, state);
            return;
        }
        let stops = self
            .runner
            .get()
            .is_some_and(|runner| runner.refused_for_stop(&error));
        task.envelope.fail(error);
        task.control.stopped = stops;
        let state = if stops {
            JobState::Cancelled
        } else {
            JobState::Failed
        };
        self.close_off_runner(slot, task, state);
    }

    /// The last step of a job no runner takes: run here, off any frame, as long as it goes
    /// on at once; parked on its storage, the wake takes it again.
    fn close_off_runner(&self, slot: &JobSlot, task: JobTask, state: JobState) {
        let mut poll = self.close_job(slot, task, state);
        while let JobPoll::Continue(task) = poll {
            poll = self.step_job(task);
        }
    }

    /// Ends the jobs the runner refused: their caller gets the reason. A service of the
    /// lot, never a frame. The number ended.
    fn service_refused(&self) -> usize {
        let mut ended = 0;
        while let Some(refused) = self.refused.pop() {
            let SpawnRefused { task, error } = *refused;
            let Some(slot) = self.jobs.slot(task.control.id) else {
                continue;
            };
            self.close_refused(slot, task, error);
            ended += 1;
        }
        ended
    }

    /// One step of the job of a command a provider inscribed (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md,
    /// §3.14.1): its first hands the call to the transport of its provider
    /// and parks, as a job that waits on its storage, no thread waiting; taken up by the pass of
    /// service once the answer came, the next relays it and ends the job. Cancelled before it
    /// left, it ends `cancelled` without leaving; once left, its cancel goes to the transport
    /// (`cancel_job`), whose answer ends it, `cancelled` whatever came.
    #[cfg(feature = "federation")]
    fn step_federated(&self, slot: &JobSlot, mut task: JobTask) -> JobPoll {
        if let Some((state, _)) = task.control.closing {
            return self.close_job(slot, task, state);
        }
        // A wake of a step before this one is spent: only one after it takes the job up again.
        slot.forget_storage_wake();
        slot.forget_sleep_wake();
        if !task.control.handed {
            if slot.cancel.load(Ordering::Acquire) {
                let outcome = crate::federation::ProviderOutcome::Cancelled { started: false };
                let state = self.settle_federated(&mut task.envelope, task.decl, outcome, true);
                return self.close_job(slot, task, state);
            }
            let handed = match (task.envelope.command, task.envelope.args.as_deref()) {
                (Some(command), Some(args)) => self.hand_to_provider(
                    task.control.id,
                    command,
                    args,
                    (
                        task.envelope.invocation,
                        task.envelope.track,
                        task.envelope.dry_run,
                    ),
                ),
                _ => Err(crate::gate::internal()),
            };
            match handed {
                Ok(crate::federation::Handed::Left) => {}
                // Its provider disabled since the gate, or closed by the program that stops: it
                // never left.
                Ok(crate::federation::Handed::Disabled) => {
                    let outcome = crate::federation::ProviderOutcome::Cancelled { started: false };
                    let state = self.settle_federated(&mut task.envelope, task.decl, outcome, true);
                    return self.close_job(slot, task, state);
                }
                Err(error) => {
                    task.envelope.fail(error);
                    return self.close_job(slot, task, JobState::Failed);
                }
            }
            task.control.handed = true;
            // Against `cancel_job`, which writes the cancel, passes a barrier, then looks for the
            // call in its case: one of the two sees the other, and the transport hears it.
            fence(Ordering::SeqCst);
            if slot.cancel.load(Ordering::Relaxed) {
                self.cancel_provider_call(task.control.id);
            }
            return self.park(slot, task, Parking::Wait);
        }
        let Some(outcome) = self.take_provider_outcome(task.control.id) else {
            return self.park(slot, task, Parking::Wait);
        };
        let cancelled = slot.cancel.load(Ordering::Acquire);
        let state = self.settle_federated(&mut task.envelope, task.decl, outcome, cancelled);
        self.close_job(slot, task, state)
    }

    /// Publishes the progress of the job `id`, started by `invocation` on `track`, which waits
    /// for the answer of a provider: `job.progress`, its ratio in thousandths and its stage.
    #[cfg(feature = "federation")]
    pub(crate) fn publish_job_progress(
        &self,
        id: JobId,
        (invocation, track): (InvocationId, TrackId),
        permille: u32,
        stage: u32,
    ) {
        let Some(slot) = self.jobs.slot(id) else {
            return;
        };
        slot.progress.store(permille, Ordering::Release);
        slot.stage.store(stage, Ordering::Release);
        self.job_event(
            false,
            id,
            invocation,
            track,
            [u64::from(permille), u64::from(stage)],
        );
    }

    /// Takes a parked job again: what it waited on came (a sleep due, an answer, room made, a
    /// process a command launched that ended). `true` when it was parked. A wake that comes
    /// while the job goes to sleep is never lost, and a job a person paused stays paused:
    /// [`Registry::resume_job`] gives neither.
    pub fn wake_job(&self, id: JobId) -> bool {
        self.jobs.slot(id).is_some_and(|slot| {
            // Before the flag every wake raises: a pass that forgets that flag, then reads
            // this one, never loses the wake of a sleep.
            slot.sleep_woken.store(true, Ordering::SeqCst);
            self.take_up_woken(slot)
        })
    }

    /// Takes a parked job again: an operation of storage it waits on ended. `true` when it
    /// was parked.
    fn wake_job_for_storage(&self, id: JobId) -> bool {
        self.jobs
            .slot(id)
            .is_some_and(|slot| self.take_up_woken(slot))
    }

    /// Raises the wake of `slot`, then takes its task again when it is parked.
    fn take_up_woken(&self, slot: &JobSlot) -> bool {
        slot.storage_woken.store(true, Ordering::SeqCst);
        // Closes the wake against the keeping of a job that waits (`park`): the flag
        // written, then the task looked for; one of the two sees the other.
        fence(Ordering::SeqCst);
        let Some(task) = slot.parked.pop() else {
            return false;
        };
        self.spawn_or_fail(slot, task);
        true
    }

    /// Answers the waits of `source` whose job ended, whose events came, or whose deadline
    /// passed: never a blocked thread. The endpoint calls it after it took the envelopes out
    /// (`take_outbound`): the ends of jobs it took are kept then, and the waits they meet are
    /// answered here, nothing waking the endpoint for them.
    pub fn service_waits(&self, source: &mut crate::endpoint::CallSource) -> Vec<Box<Envelope>> {
        let now = self.clock.now().0;
        let mut answered = Vec::new();
        self.service_confirmations(source, &mut answered);
        // The answers of the calls approved carry their keys already; those of the waits follow.
        let born = answered.len();
        let (origin, author) = (source.origin, source.author);
        let answer = |invocation, status| {
            let mut envelope = Box::new(Envelope::new(invocation, TrackId::MAIN, origin, author));
            envelope.status = status;
            envelope
        };
        source.waits.retain_mut(|waiting| {
            let late = now >= waiting.deadline_ns;
            match &mut waiting.on {
                WaitOn::Job { job, report } => {
                    // A report waits for the result kept, not only for the end.
                    let over = self.job_info(*job).is_none_or(|info| {
                        info.state.is_over() && (!*report || self.has_job_outcome(*job))
                    });
                    if over && !*report {
                        // The final envelope of the job is the one answer.
                        return false;
                    }
                    if !over && !late {
                        return true;
                    }
                    let mut envelope = answer(
                        waiting.invocation,
                        if *report {
                            Status::Done
                        } else {
                            Status::Pending
                        },
                    );
                    envelope.job = Some(*job);
                    if *report {
                        envelope.result = Some(Box::new(self.job_report(*job)));
                    }
                    answered.push(envelope);
                    false
                }
                WaitOn::Prepared(wait) => {
                    // Over, its final envelope is the one answer.
                    if !wait.waits() {
                        return false;
                    }
                    if !late {
                        return true;
                    }
                    // `pending`, with its job only once one started; nothing once the call
                    // ended meanwhile.
                    if let AtDeadline::Pending(job) = wait.at_deadline() {
                        let mut envelope = answer(waiting.invocation, Status::Pending);
                        envelope.job = job;
                        answered.push(envelope);
                    }
                    false
                }
                WaitOn::Events {
                    topics,
                    after,
                    limit,
                    looked,
                } => {
                    // Nothing numbered past where it looked: it sleeps on, reading nothing.
                    if !late && self.events_level() <= *looked {
                        return true;
                    }
                    // Before its deadline, it reads past where it looked only (nothing of its
                    // topics lies before); at its deadline, from `after`, so that its page says
                    // the same `last` as ever.
                    let from = if late { *after } else { *looked };
                    let read = self.read_events(topics, from, *limit);
                    if read.events.is_empty() && read.gaps.is_empty() && !late {
                        *looked = read.level;
                        return true;
                    }
                    let mut envelope = answer(waiting.invocation, Status::Done);
                    envelope.result = Some(Box::new(crate::commands::event_page(self, read)));
                    answered.push(envelope);
                    false
                }
                WaitOn::Topics(wait) => {
                    // Nothing numbered past where it looked: it sleeps on, reading nothing.
                    if !late && self.events_level() <= wait.looked {
                        return true;
                    }
                    let (met, gap) = self.judge_topic_events(wait);
                    // After a gap, and at the deadline, the state is judged: what it reads then
                    // is the answer, never a failure.
                    let found = met.or_else(|| {
                        (gap || late)
                            .then(|| wait.condition.holds(self, &wait.args))
                            .flatten()
                    });
                    if found.is_none() && !late {
                        return true;
                    }
                    let mut envelope = answer(waiting.invocation, Status::Done);
                    envelope.track = wait.track;
                    // The answer of the type the command declares is taken as it is; another
                    // goes through the same copy and check as the answer given at once, an
                    // answer of another type being a defect of its module.
                    let given = wait.condition.answer(found, wait.lost, self, &wait.args);
                    let written: Result<Box<dyn Reflect>, CommandError> =
                        if core::ptr::eq(given.type_desc(), wait.result) {
                            Ok(given)
                        } else {
                            wait.result
                                .default_value
                                .map(|make| make())
                                .ok_or_else(crate::gate::internal)
                                .and_then(|mut result| {
                                    write_topic_answer(result.as_mut(), &*given)?;
                                    Ok(result)
                                })
                        };
                    match written {
                        Ok(result) => envelope.result = Some(result),
                        Err(error) => envelope.fail(error),
                    }
                    answered.push(envelope);
                    false
                }
                // Its end comes through the outbound queue; at its deadline, `pending`.
                WaitOn::Held => {
                    if late {
                        answered.push(answer(waiting.invocation, Status::Pending));
                    }
                    !late
                }
                WaitOn::Ending(wait) => {
                    // Nothing numbered past where it looked: it sleeps on, reading nothing.
                    if !late && self.events_level() <= wait.looked {
                        return true;
                    }
                    let (event, lost) = self.look_for_end(wait);
                    let ended = event.is_some()
                        || ((lost || late)
                            && wait
                                .decl
                                .ending
                                .is_some_and(|decl| decl.answer.answered(self, &wait.ending)));
                    if !ended && !late {
                        return true;
                    }
                    let mut envelope = answer(waiting.invocation, Status::Pending);
                    envelope.command = Some(wait.command);
                    envelope.track = wait.track;
                    if ended {
                        let (outcome, result) =
                            self.answer_ending(wait.decl, &wait.ending, event.as_ref());
                        envelope.result = result;
                        crate::gate::finish(&mut envelope, outcome);
                    } else {
                        envelope.after_pending = wait.decl.ending.map(|decl| decl.after_pending);
                    }
                    answered.push(envelope);
                    // Its module is told below, at the end of this service: no wake for it.
                    waiting.let_go();
                    false
                }
            }
        });
        if let Some(nearest) = &source.nearest {
            nearest.set(&source.waits);
        }
        // The waits of an end gone, here or since the last turn, are told to their modules.
        self.end_owed_endings();
        // An answer born of a wait carries the key of request its call holds in flight, whatever
        // the route that hands it back: it is kept under it. Nothing when no wait answered, nor for
        // a source that holds none.
        if answered.len() > born && source.holds_keys_in_flight() {
            for envelope in &mut answered[born..] {
                envelope.request_key = source.key_in_flight(envelope.invocation).map(str::to_owned);
            }
        }
        answered
    }

    /// Registers a wait of `source`: `false` when its table is full
    /// (`command.max_waiting_calls`).
    pub(crate) fn register_wait(
        &self,
        source: &mut crate::endpoint::CallSource,
        invocation: InvocationId,
        deadline_ns: u64,
        on: WaitOn,
    ) -> bool {
        if !self.wait_has_room(source) {
            return false;
        }
        Self::hold_wait(source, Waiting::new(self, invocation, deadline_ns, on));
        // A wait of events counted now: what the sorter numbered before it saw the count wakes
        // no one, so the wait looks itself, and wakes the endpoint when it finds something;
        // finding nothing, it keeps how far it looked, so no service reads that again.
        if let Some(Waiting {
            on: WaitOn::Events { topics, looked, .. },
            ..
        }) = source.waits.last_mut()
        {
            match self.events_unseen_up_to(topics, *looked) {
                Some(level) => *looked = level,
                None => self.wake(),
            }
        }
        true
    }

    /// The host that serves `source` holds the call `invocation`, whose `pending` came by the
    /// boundary of its track marked that its answer follows, until its end
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): a wait of the source, no thread
    /// blocked, counted among `command.max_waiting_calls`, whose deadline is now plus
    /// `job.wait_max_ms` as it is now. The nearest deadline of the source is lowered to it
    /// (`CallSource::take_nearest_advanced` says whether it moved). `false`, nothing held, when
    /// the table of the waits is full, when the caller may not wait, or when `job.wait_max_ms`
    /// is 0: the host then gives the `pending` at once, unmarked, so that the call never waits
    /// without end. At its deadline, the service of the waits answers it `pending`
    /// (`service_waits`); its end, come before, takes it out (`CallSource::drop_wait`).
    pub fn hold_marked_answer(
        &self,
        source: &mut crate::endpoint::CallSource,
        invocation: InvocationId,
    ) -> bool {
        self.wait_deadline(u32::MAX)
            .is_some_and(|deadline| self.register_wait(source, invocation, deadline, WaitOn::Held))
    }

    /// Whether `source` holds one more wait (`command.max_waiting_calls`).
    fn wait_has_room(&self, source: &crate::endpoint::CallSource) -> bool {
        let max = usize::try_from(LiveSettings::get(&self.live.max_waiting_calls)).unwrap_or(0);
        source.waits.len() < max
    }

    /// `source` holds `waiting`, its nearest deadline lowered to it.
    fn hold_wait(source: &mut crate::endpoint::CallSource, waiting: Waiting) {
        let deadline_ns = waiting.deadline_ns;
        source.waits.push(waiting);
        if let Some(nearest) = &source.nearest
            && nearest.lower(deadline_ns)
        {
            source.nearest_advanced = true;
        }
    }

    /// The gate waits for the end of a call of the command `command` whose handler noted it
    /// (`ControlCtx::end_on_event`) and answered `pending` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3). The wait is registered in the order of its side of the protocol
    /// (`Waiting::ending`); an outcome written already answers now. Otherwise the wait holds the
    /// call, which answers `pending` with an answer to follow. A caller that cannot wait, a wait
    /// of no length, or a source whose waits are full, gets `pending` now, with the command that
    /// reads the outcome; its module is told the end at once.
    pub(crate) fn wait_for_ending(
        &self,
        (command, decl, track): (crate::decl::CommandId, &'static CommandDecl, TrackId),
        ending: crate::decl::Ending,
        source: Option<&mut crate::endpoint::CallSource>,
        wait_ms: u32,
    ) -> EndingStart {
        let Some(ending_decl) = decl.ending else {
            return EndingStart::Answered(Err(crate::gate::internal()), None);
        };
        let topics = self
            .commands
            .get(command.index())
            .and_then(|known| known.ending);
        let held = match (topics, self.wait_deadline(wait_ms), source) {
            (Some(topics), Some(deadline), Some(source)) if self.wait_has_room(source) => {
                Some((topics, deadline, source))
            }
            _ => None,
        };
        let Some((topics, deadline, source)) = held else {
            ending_decl.answer.ended(self, &ending);
            return EndingStart::Pending(ending_decl.after_pending);
        };
        let mut waiting = Waiting::ending(
            self,
            deadline,
            EndingWait::new((command, decl, track), ending, topics),
        );
        if ending_decl.answer.answered(self, &ending) {
            let (outcome, result) = self.answer_ending(decl, &ending, None);
            waiting.let_go();
            drop(waiting);
            self.end_owed_endings();
            return EndingStart::Answered(outcome, result);
        }
        Self::hold_wait(source, waiting);
        EndingStart::Waits
    }

    /// Looks for the end of `wait` past where it looked, up to the level of the sorter: the
    /// event of its end when it came, and whether events of its topics were lost meanwhile.
    fn look_for_end(&self, wait: &mut EndingWait) -> (Option<crate::events::EventRecord>, bool) {
        let mut lost = false;
        // The records read at a time, those of a page of `event.read`: it reads on until it
        // found its end or reached the level of the sorter. One atomic read.
        let page = usize::try_from(LiveSettings::get(&self.live.event_read_limit))
            .unwrap_or(usize::MAX)
            .max(1);
        loop {
            let read = self.read_events(wait.topics(), wait.looked, page);
            lost |= !read.gaps.is_empty();
            let found = read
                .events
                .iter()
                .find(|event| wait.is_its_end(event))
                .copied();
            // A page full of records, marks of losses counted: more wait past it.
            let more = read.more;
            wait.looked = if more {
                read.last.max(wait.looked)
            } else {
                read.level.max(read.last).max(wait.looked)
            };
            if found.is_some() || !more {
                return (found, lost);
            }
        }
    }

    /// Judges the events of the topics of `wait` past where it looked, up to the level of the
    /// sorter, by its condition (`TopicCondition::met`): what the first that meets it found, and
    /// whether events of its topics were lost meanwhile (their count added to `wait.lost`). Read
    /// a page at a time, the pages of `event.read`, until it found or reached the level.
    fn judge_topic_events(
        &self,
        wait: &mut TopicsWait,
    ) -> (Option<crate::events::TopicWaitWords>, bool) {
        let mut gap = false;
        let page = usize::try_from(LiveSettings::get(&self.live.event_read_limit))
            .unwrap_or(usize::MAX)
            .max(1);
        loop {
            let read = self.read_events(&wait.topics, wait.looked, page);
            for (_, lost) in &read.gaps {
                gap = true;
                wait.lost = wait.lost.saturating_add(*lost);
            }
            let found = read
                .events
                .iter()
                .find_map(|event| wait.condition.met(self, event, &wait.args));
            let more = read.more;
            wait.looked = if more {
                read.last.max(wait.looked)
            } else {
                read.level.max(read.last).max(wait.looked)
            };
            if found.is_some() || !more {
                return (found, gap);
            }
        }
    }

    /// The wait on topics a handler gives (`ObserveCtx::wait_on_topics`) for the call
    /// `invocation` on `track` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1 and §3.7.3). A caller that cannot wait, a wait of no length, or no source to hold it: the answer
    /// of the state, now, in `out`. Otherwise, a source whose waits are full refuses it
    /// (`command.busy`); else the wait is inscribed in its one order (`Waiting::topics`), and
    /// the condition judged on the state: true, the answer now, in `out`, the wait let go;
    /// false, the module asked to publish again (`TopicCondition::nudge`), the wait held by the
    /// source, `pending`.
    pub(crate) fn wait_on_topics(
        &self,
        source: Option<&mut crate::endpoint::CallSource>,
        (invocation, track): (InvocationId, TrackId),
        wait: crate::events::TopicWait<'_>,
        out: &mut dyn Reflect,
    ) -> Result<crate::decl::Applied, CommandError> {
        let condition = wait.condition;
        let (Some(deadline), Some(source)) = (self.event_wait_deadline(wait.wait_ms), source)
        else {
            let found = condition.holds(self, &wait.args);
            return write_topic_answer(out, &*condition.answer(found, 0, self, &wait.args));
        };
        if !self.wait_has_room(source) {
            return Err(self.busy(track));
        }
        let waiting = Waiting::topics(
            self,
            invocation,
            deadline,
            TopicsWait {
                topics: wait.topics.to_vec(),
                args: wait.args,
                condition,
                track,
                result: out.type_desc(),
                looked: 0,
                lost: 0,
            },
        );
        if let Some(found) = condition.holds(self, &wait.args) {
            drop(waiting);
            return write_topic_answer(out, &*condition.answer(Some(found), 0, self, &wait.args));
        }
        condition.nudge(self);
        Self::hold_wait(source, waiting);
        Ok(crate::decl::Applied::Pending)
    }

    /// The final answer of the end `ending` of a command of `decl`, built by its module from
    /// the outcome it wrote (`EndingAnswer::answer`), with its result.
    fn answer_ending(
        &self,
        decl: &'static CommandDecl,
        ending: &crate::decl::Ending,
        event: Option<&crate::events::EventRecord>,
    ) -> (crate::decl::HandlerResult, Option<Box<dyn Reflect>>) {
        let (Some(ending_decl), Some(make)) = (decl.ending, decl.result.default_value) else {
            return (Err(crate::gate::internal()), None);
        };
        let mut result = make();
        let outcome = match ending_decl
            .answer
            .answer(self, ending, event, result.as_mut())
        {
            // A final answer is never `pending` again: nothing would answer the call after it.
            Ok(crate::decl::Applied::Pending) => Err(crate::gate::internal()),
            outcome => outcome,
        };
        (outcome, Some(result))
    }

    /// Tells the modules the waits of an end gone since the last turn
    /// (`EndingAnswer::ended`): one atomic read when none is owed; the lock of the list only
    /// when one is. Called by the gate, the service of the waits, the end of a source, and at the
    /// head of each pass of node S2, never by a step of a track.
    pub(crate) fn end_owed_endings(&self) {
        let owing = &self.endings_owed;
        if !owing.owes() {
            return;
        }
        // The kept list, taken out of its lock; exchanged with the owed list under that one;
        // the modules told out of every lock; the list, emptied, kept again with its places.
        let mut told: Vec<_> = core::mem::take(&mut *owing.spare.locked());
        {
            let mut owed = owing.owed.locked();
            owing.count.fetch_sub(owed.len(), Ordering::AcqRel);
            core::mem::swap(&mut *owed, &mut told);
        }
        for (decl, ending) in told.drain(..) {
            decl.answer.ended(self, &ending);
        }
        let mut spare = owing.spare.locked();
        if spare.capacity() < told.capacity() {
            *spare = told;
        }
    }

    /// The deadline of a wait of events of `wait_ms`, bounded by `event.read_wait_max_ms`.
    pub(crate) fn event_wait_deadline(&self, wait_ms: u32) -> Option<u64> {
        self.deadline_within(wait_ms, &self.live.event_read_wait_max_ms)
    }

    /// The deadline of a wait of `wait_ms`, bounded by `job.wait_max_ms`; `None` when the
    /// caller may not wait (the main thread of a browser) or asked no wait.
    pub(crate) fn wait_deadline(&self, wait_ms: u32) -> Option<u64> {
        self.deadline_within(wait_ms, &self.live.job_wait_max_ms)
    }

    /// The deadline of a wait of `wait_ms`, bounded by the setting `most`.
    fn deadline_within(&self, wait_ms: u32, most: &core::sync::atomic::AtomicU32) -> Option<u64> {
        self.bounded_wait_ms(wait_ms, most)
            .map(|bounded| self.clock.now().0 + u64::from(bounded) * NS_PER_MS)
    }

    /// A wait of `wait_ms`, bounded by the setting `most`: `None` when the caller may not wait
    /// (the main thread of a browser), asked no wait, or the bound is 0. The one bound of every
    /// wait of a call, whatever reads it: a deadline of the registry, or the wait of a call again
    /// its host bounds (`Registry::joined_wait`). No clock read.
    pub(crate) fn bounded_wait_ms(
        &self,
        wait_ms: u32,
        most: &core::sync::atomic::AtomicU32,
    ) -> Option<u32> {
        if !self.host.caller_may_wait || wait_ms == 0 {
            return None;
        }
        let bounded = wait_ms.min(LiveSettings::get(most));
        (bounded > 0).then_some(bounded)
    }

    /// The report of a job, as `job.status` gives it.
    pub(crate) fn job_report(&self, id: JobId) -> crate::commands::JobReport {
        let info = self.job_info(id);
        let outcome = info
            .filter(|info| info.state.is_over())
            .and_then(|_| self.job_outcome(id));
        crate::commands::JobReport {
            id: id.to_string(),
            command: info
                .and_then(|info| self.command_name(crate::decl::CommandId(info.command)))
                .map_or_else(String::new, str::to_owned),
            state: info
                .map_or(JobState::Free, |info| info.state)
                .as_str()
                .to_owned(),
            progress_permille: info.map_or(0, |info| info.progress),
            stage: info.map_or(0, |info| info.stage),
            // The code of its word, or that of the envelope kept when the code is foreign to
            // the registry: a failed job always says why.
            error: info
                .filter(|info| info.state.is_over())
                .and_then(|_| {
                    self.job_error(id)
                        .map(|code| code.as_str().to_owned())
                        .or_else(|| {
                            outcome
                                .as_ref()
                                .and_then(Envelope::error_code_text)
                                .map(str::to_owned)
                        })
                })
                .unwrap_or_default(),
            result: outcome.map_or_else(String::new, |envelope| envelope.to_json(self)),
            stopped: false,
            // A replay whose stop was asked waits for no one: its request is refused.
            waits_for_person: self
                .replay_waits_for(id)
                .filter(|_| !self.job_cancel_asked(id))
                .map_or_else(String::new, |token| format!("{token:x}")),
        }
    }

    /// Whether a stop of the job `id` was asked (`job.cancel`): it ends at its next step.
    pub(crate) fn job_cancel_asked(&self, id: JobId) -> bool {
        self.jobs
            .slot(id)
            .is_some_and(|slot| slot.cancel.load(Ordering::Acquire))
    }
}

/// Thousandths of a finished job: the whole of it.
const PERMILLE_DONE: u32 = PERMILLE_WHOLE;

/// The error of a job unknown, or whose place was reused.
pub(crate) fn unknown_job() -> CommandError {
    CommandError::new(
        codes::NOT_FOUND,
        t3dd_base::message!("no job of that handle: unknown, or its end is no longer kept"; hint_command = "job.list"),
    )
}

/// The error of a cancelled job.
fn cancelled() -> CommandError {
    CommandError::new(
        codes::CANCELLED,
        t3dd_base::message!("the job was cancelled; what it wrote stays"),
    )
}
