//! The background jobs (docs/design/commandes.md §3.7.1, §3.18.6): one model for every long
//! action. A job runs on the scheduler of the engine through `BackgroundRunner`, never on a
//! thread of its own and never in a frame; its state is a word the job moves forward, read
//! without a lock. A job is cancelled honestly, pauses and resumes in the process
//! (`resumable = in_process`), or resumes from a checkpoint after a relaunch
//! (`resumable = checkpoint`). The last `job.finished_kept` ends are kept.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::num::NonZeroU32;

use t3dd_base::{RawHandle, TrackId};
use t3dd_collections::BoundedQueue;
use t3dd_reflect::Reflect;

use crate::codes;
use crate::context::{CallSite, ControlCtx, DestroyCtx, JobCtx, ObserveCtx, PersistCtx};
use crate::decl::{CommandDecl, Entry, JobPriority, JobStep};
use crate::envelope::{Envelope, Status, Warnings};
use crate::error::{CommandError, built};
use crate::ids::{InvocationId, JobId};
use crate::persist::{
    self, FileWrite, PersistOptions, StorageCalls, StorageLog, StoragePath, StorageRoot,
    StorageWake,
};
use crate::registry::Registry;
use crate::settings::{LiveSettings, NS_PER_MS};

/// The state of a job, as `job.status` reads it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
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

impl JobState {
    fn from_word(word: u8) -> Self {
        match word {
            1 => Self::Running,
            2 => Self::Paused,
            3 => Self::Finished,
            4 => Self::Failed,
            5 => Self::Cancelled,
            6 => Self::Finishing,
            _ => Self::Free,
        }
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
    pause: AtomicBool,
    progress: AtomicU32,
    stage: AtomicU32,
    command: AtomicU32,
    ended: AtomicU64,
    /// An operation of storage the job waits on has ended: set by the service of storage,
    /// read by the job as it parks.
    storage_woken: AtomicBool,
    parked: BoundedQueue<JobTask>,
    /// The rank of the code of its failure (`Registry::code_rank`), `u32::MAX` without:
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

/// The word of a place being taken: its generation changes before it shows `Running`, so
/// that an old handle never reads the new job.
const CLAIMING: u8 = 7;

/// The word of a place reserved for a job not yet started: neither free nor a job, read as
/// unknown by `job.list` and `job.status` until the start.
const RESERVED: u8 = 8;

/// The table of jobs: fixed places, a state word each.
pub(crate) struct JobTable {
    slots: Box<[JobSlot]>,
    ends: AtomicU64,
    /// The jobs running or paused: at most `job.max_running`.
    running: AtomicU32,
}

impl JobTable {
    pub(crate) fn new(count: u32) -> Self {
        Self {
            slots: (0..count.max(1))
                .map(|_| JobSlot {
                    generation: AtomicU32::new(0),
                    state: AtomicU8::new(JobState::Free as u8),
                    cancel: AtomicBool::new(false),
                    pause: AtomicBool::new(false),
                    progress: AtomicU32::new(0),
                    stage: AtomicU32::new(0),
                    command: AtomicU32::new(0),
                    ended: AtomicU64::new(0),
                    storage_woken: AtomicBool::new(false),
                    parked: BoundedQueue::new(core::num::NonZeroUsize::MIN),
                    error_rank: AtomicU32::new(u32::MAX),
                    outcome: std::sync::Mutex::new(None),
                })
                .collect(),
            ends: AtomicU64::new(0),
            running: AtomicU32::new(0),
        }
    }

    fn slot(&self, id: JobId) -> Option<&JobSlot> {
        let slot = self.slots.get(usize::try_from(id.raw().index()).ok()?)?;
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
                JobState::Running as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .ok()?;
        Some(id)
    }

    /// Gives a place reserved back, free: from its reserved word only.
    fn give_back(&self, place: ReservedPlace) {
        if let Some(slot) = self.slot(place.id())
            && slot
                .state
                .compare_exchange(
                    RESERVED,
                    JobState::Free as u8,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
        {
            self.release();
        }
    }

    /// Frees the place of a job the runner refused before it ever ran.
    fn free_unrun(&self, id: JobId) {
        if let Some(slot) = self.slot(id)
            && slot
                .state
                .compare_exchange(
                    JobState::Running as u8,
                    JobState::Free as u8,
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
                if word == JobState::Free as u8 {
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
                (Some(rank), _) => (rank, JobState::Free as u8),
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
            slot.error_rank.store(u32::MAX, Ordering::Release);
            slot.cancel.store(false, Ordering::Release);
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
}

/// What the housekeeping after a checkpoint decided at its first run: the same at each run
/// again of the step (its storage answered later), whatever the table or the locks say
/// meanwhile, so that each run asks the storage the same operations.
pub(crate) struct Housekeeping {
    /// The points of its folder it erases, marked as held until then.
    chosen: Vec<StoragePath>,
    /// What registries gone left that it harvests, their locks held until then.
    harvested: Harvest,
}

/// What a harvest takes: the folders of registries gone with no checkpoint, by token, and
/// the files made aside a death at a freeze left, each with its lock, held.
#[derive(Default)]
struct Harvest {
    folders: Vec<(String, persist::StorageLock)>,
    aside: Vec<(StoragePath, persist::StorageLock)>,
}

impl JobControl {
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

    /// The bytes the checkpoint it resumes from kept.
    pub fn resumed_state(&self) -> &[u8] {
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

    /// The name of its command.
    pub fn command(&self) -> &'static str {
        self.decl.name
    }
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
pub trait BackgroundRunner: Send + Sync {
    /// Runs `job` on the band of its priority; the job comes back to
    /// `Registry::step_job` until it is over. Refused, the job comes back with the reason.
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>>;
}

/// A job the runner refused, given back with the reason.
pub struct SpawnRefused {
    /// The job.
    pub task: JobTask,
    /// Why.
    pub error: CommandError,
}

/// A wait of a caller, served by its endpoint without blocking a thread.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Waiting {
    /// The call that waits.
    pub invocation: InvocationId,
    /// When it answers anyway, on the monotonic clock of the registry.
    pub deadline_ns: u64,
    /// What it waits for.
    pub on: WaitOn,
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
    },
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

// The life of a checkpoint (docs/design/commandes.md §3.4, amendments 13 to 16). The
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
// |                   |                                  | no checkpoint and the free `.new` (taken,    | harvested by the next freeze or    |
// |                   |                                  | checked, erased while held, given back)      | housekeeping of any registry       |
// | written           | `.ckpt`, the folder held         | its job, at each checkpoint                  | the point, resumable               |
// | left              | the same, its job over           | its job, cancelled: keeps it to resume       | the point, resumable               |
// | resuming          | the same, marked in the table    | a resume: adopts the folder if it must and   | the point, resumable               |
// |                   |                                  | marks the point in one hold of the table     |                                    |
// |                   |                                  | (one at a time), reads it, starts the job;   |                                    |
// |                   |                                  | refused or cancelled before the start, the   |                                    |
// |                   |                                  | mark goes, the file never moved              |                                    |
// | erased            | nothing                          | its job at its last step, by its log, before | the point                          |
// |                   |                                  | its end is posted; the resume, once its job  |                                    |
// |                   |                                  | started; the housekeeping of its folder      |                                    |
// |                   |                                  | (chosen and marked under the table's lock,   |                                    |
// |                   |                                  | erased, its mark given back)                 |                                    |
// | resumed, not      | the point, marked for the life   | nobody: the resume that could not erase it   | two points for one job: the old,   |
// | erasable          | of the registry                  | keeps it marked, `io_failed` said            | and the one the resumed job wrote; |
// |                   |                                  |                                              | the next resume takes either as a  |
// |                   |                                  |                                              | point of its own, the job runs     |
// |                   |                                  |                                              | again from it                      |
// | left by a death   | `.ckpt`, the folder's lock free  | a resume of another registry, which adopts   | —                                  |
// | adopted           | the same, its lock held by the   | the resume that adopted it: starts, erases;  | the folder, free again             |
// |                   | registry that resumes from it    | then gives the lock back once nothing of it  |                                    |
// |                   |                                  | is marked, the folder erased first, its lock |                                    |
// |                   |                                  | file while held, when it holds no checkpoint |                                    |
// |                   |                                  | at all                                       |                                    |
// | (end)             | nothing, when its folder holds   | the registry as it ends: its folder erased,  | its lock file, free: harvested     |
// |                   | no checkpoint                    | its lock file while held, then its lock      | later                              |
// |                   |                                  | given back                                   |                                    |
//
// A death between the start of a job resumed and the erasing of its old point leaves two
// points for one job, both resumable: a resume of either runs the job again from that
// point; the other stays until resumed or erased by the housekeeping of its folder.
// `job.list {resumable: true}` only reads: the points of its own folder and of the folders
// whose lock is free, none adopted, nothing erased; a point gone meanwhile is skipped. A
// folder whose lock is held is never read nor touched.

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

/// Whether `token` is the token of a folder: 32 hexadecimal digits.
fn is_folder_token(token: &str) -> bool {
    token.len() == 32 && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The token of the folder a checkpoint is in: the first part of its path.
fn folder_token(path: &StoragePath) -> String {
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

/// The folders of checkpoints of a registry: its own, and those of registries gone that a
/// resume adopts for its time. Touched by jobs and callers, never by a frame.
pub(crate) struct CheckpointFolders {
    /// The lock of its own folder, created held at its freeze; `None` when the storage
    /// could not make it (its checkpoints are then refused).
    own: Option<persist::StorageLock>,
    /// The folders its resumes adopted, by token, each with its lock, given back once
    /// nothing in it is resumed by this registry.
    adopted: Vec<(String, persist::StorageLock)>,
    /// The checkpoints a resume or the housekeeping of this registry holds: one at a time.
    resuming: Vec<StoragePath>,
    /// The checkpoints resumed that could not be erased: marked for the life of the
    /// registry, never resumed again by it.
    unerased: Vec<StoragePath>,
}

impl CheckpointFolders {
    /// The folders of a registry of token `token`: its own lock created held now.
    pub(crate) fn at_freeze(storage: &dyn persist::StorageBackend, token: &str) -> Self {
        Self {
            own: folder_lock_path(token)
                .ok()
                .and_then(|path| storage.create_locked(&path).ok()),
            adopted: Vec::new(),
            resuming: Vec::new(),
            unerased: Vec::new(),
        }
    }

    /// Whether `path` is held by this registry: resumed, cleared, or unerasable.
    fn holds(&self, path: &StoragePath) -> bool {
        self.resuming.contains(path) || self.unerased.contains(path)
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
    /// Starts the job of a call: `pending` and its id, or, when nothing runs jobs, a failure.
    pub(crate) fn start_job(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        _wait_ms: u32,
    ) {
        let resumed = (0, Vec::new());
        self.start_job_from(envelope, decl, resumed);
    }

    fn start_job_from(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        resumed: (u32, Vec<u8>),
    ) {
        match self.reserve_job() {
            Ok(place) => {
                // Refused, the envelope says why; the state given back has nothing to keep.
                let _given_back = self.launch_reserved(envelope, decl, place, resumed);
            }
            Err(error) => envelope.fail(error),
        }
    }

    /// Takes the place of a job before it starts, hidden until then: refused when nothing
    /// runs jobs or the table is full (`busy`).
    pub(crate) fn reserve_job(&self) -> Result<ReservedPlace, CommandError> {
        if self.runner.get().is_none() {
            return Err(Registry::no_runner());
        }
        let kept = LiveSettings::get(&self.live.job_finished_kept);
        let max_running = LiveSettings::get(&self.live.job_max_running);
        self.jobs
            .claim(kept, max_running)
            .map(ReservedPlace::reserved)
            .ok_or_else(|| self.busy())
    }

    /// Gives back the place a call took for a job it did not start.
    pub(crate) fn free_reserved(&self, spawned: Option<crate::envelope::SpawnedCall>) {
        if let Some(crate::envelope::ResumeStep::Reserved(place)) =
            spawned.map(|spawned| spawned.resume)
        {
            self.free_reserved_place(place);
        }
    }

    /// Gives a place taken and never started back.
    pub(crate) fn free_reserved_place(&self, place: ReservedPlace) {
        self.jobs.give_back(place);
    }

    /// Starts the job of `envelope` in the place taken before. With nothing to run it, or
    /// refused by the runner, the place goes back free, the envelope says why, and the state
    /// it resumed from is given back.
    fn launch_reserved(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        place: ReservedPlace,
        resumed: (u32, Vec<u8>),
    ) -> Result<(), Vec<u8>> {
        let Some(runner) = self.runner.get() else {
            self.free_reserved_place(place);
            envelope.fail(Registry::no_runner());
            return Err(resumed.1);
        };
        // Its command written before its state shows it running.
        if let (Some(slot), Some(command)) = (self.jobs.slot(place.id()), envelope.command) {
            slot.command.store(command.0, Ordering::Release);
        }
        let Some(id) = self.jobs.start_reserved(place) else {
            envelope.fail(crate::gate::internal());
            return Err(resumed.1);
        };
        // Its arguments in JSON, for its checkpoints only.
        let args_json = if decl.resumable == crate::decl::Resumable::Checkpoint {
            envelope
                .args
                .as_deref()
                .map(|args| {
                    serde_json::to_vec(&t3dd_reflect::ValueToSerde(args)).unwrap_or_default()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut job_envelope = envelope.hand_over();
        job_envelope.job = Some(id);
        job_envelope.stamp = None;
        job_envelope.dry_run = false;
        let task = JobTask {
            decl,
            envelope: job_envelope,
            control: JobControl {
                id,
                resumed_stage: resumed.0,
                resumed_state: resumed.1,
                args_json,
                storage: Box::new(StorageLog::new(wake_of(id))),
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
            },
            priority: decl.priority,
        };
        envelope.status = Status::Pending;
        envelope.job = Some(id);
        if let Err(refused) = runner.spawn(task) {
            // The place goes back free, its count of running jobs with it.
            self.jobs.free_unrun(id);
            let SpawnRefused { task, error } = *refused;
            envelope.status = Status::Failed;
            envelope.job = None;
            envelope.error = Some(error);
            return Err(task.control.resumed_state);
        }
        Ok(())
    }

    fn end_job(&self, slot: &JobSlot, state: JobState) {
        self.jobs.release();
        slot.ended.store(
            self.jobs.ends.fetch_add(1, Ordering::AcqRel) + 1,
            Ordering::Release,
        );
        slot.state.store(state as u8, Ordering::Release);
    }

    /// Runs one step of a job: what the runner of the facade calls, on the band of the
    /// job's priority.
    pub fn step_job(&self, mut task: JobTask) -> JobPoll {
        let Some(slot) = self.jobs.slot(task.control.id) else {
            return JobPoll::Done;
        };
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
            slot.state.store(JobState::Paused as u8, Ordering::Release);
            return self.park(slot, task, true);
        }
        let (Some(args), Some(mut result)) =
            (task.envelope.args.take(), task.envelope.result.take())
        else {
            task.envelope.fail(crate::gate::internal());
            return self.close_job(slot, task, JobState::Failed);
        };
        slot.storage_woken.store(false, Ordering::Release);
        task.control.storage.rewind();
        let mut warnings = Warnings::default();
        let outcome = self.run_step(&mut task, args.as_ref(), result.as_mut(), &mut warnings);
        task.envelope.args = Some(args);
        task.envelope.result = Some(result);
        if task.control.storage.is_waiting() {
            // An operation of storage answers later: the step runs again from its start
            // once it has; its warnings come with that run.
            return self.park(slot, task, false);
        }
        task.control.storage.clear();
        for code in warnings.codes() {
            task.envelope.warnings.push(*code);
        }
        match outcome {
            Ok(JobStep::Continue) if task.control.sleeping => {
                task.control.sleeping = false;
                self.park(slot, task, false)
            }
            Ok(JobStep::Continue) => JobPoll::Continue(task),
            Ok(JobStep::Done) => {
                if task.decl.apply.is_none()
                    && task.envelope.status == Status::Pending
                    && !task.control.answers_pending
                {
                    task.envelope.status = Status::Done;
                }
                self.close_job(slot, task, JobState::Finished)
            }
            Err(error) => {
                task.envelope.fail(error);
                self.close_job(slot, task, JobState::Failed)
            }
        }
    }

    /// The last step of a job, toward `state`: an answer an earlier step waits on is taken
    /// first (none is ever left with the storage); then its checkpoint is erased through
    /// its log, each operation awaited (kept when cancelled, to resume); then its end goes:
    /// posted to the boundary of its track, or delivered. A death meanwhile leaves the
    /// checkpoint, resumable.
    fn close_job(&self, slot: &JobSlot, mut task: JobTask, state: JobState) -> JobPoll {
        slot.storage_woken.store(false, Ordering::Release);
        let settled = task.control.closing.is_some_and(|(_, settled)| settled);
        task.control.closing = Some((state, settled));
        if !settled {
            if !task.control.storage.settle(self.storage()) {
                return self.park(slot, task, false);
            }
            task.control.storage.clear();
            task.control.closing = Some((state, true));
        }
        if state != JobState::Cancelled
            && let Some(checkpoint) = task.control.checkpoint.clone()
        {
            task.control.storage.rewind();
            let removed =
                StorageCalls::new(self.storage(), &mut task.control.storage).remove(&checkpoint);
            if task.control.storage.is_waiting() {
                return self.park(slot, task, false);
            }
            if removed.is_err_and(|error| !error.not_found) {
                task.envelope.warnings.push(codes::IO_FAILED);
            }
            task.control.checkpoint = None;
        }
        task.control.storage.clear();
        task.control.closing = None;
        if state == JobState::Finished && task.decl.apply.is_some() {
            task.control.ending = true;
            slot.state
                .store(JobState::Finishing as u8, Ordering::Release);
            return self.post_job_end(slot, task);
        }
        self.finish_job(slot, task, state);
        JobPoll::Done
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
                };
                return run(args, result, &mut ctx);
            }
            entry => {
                let site = CallSite {
                    registry: self,
                    track,
                    tick: t3dd_base::TickIndex(0),
                    warnings,
                    source: None,
                    gestures: None,
                    steps: None,
                    files: Some(&mut *task.control.storage),
                    invocation,
                    spawned: task.envelope.spawned.take(),
                };
                // What the handler keeps of the job it starts (its place, a refusal) is read
                // back for the next run of the call.
                let mut spawned = None;
                let applied = match entry {
                    Entry::Persist(handler) => {
                        let mut ctx = PersistCtx { site, world: None };
                        let applied = handler(args, result, &mut ctx);
                        spawned = ctx.site.spawned.take();
                        applied
                    }
                    Entry::Observe(handler) => {
                        let mut ctx = ObserveCtx { site, world: None };
                        let applied = handler(args, result, &mut ctx);
                        spawned = ctx.site.spawned.take();
                        applied
                    }
                    Entry::Control(handler) => {
                        let mut ctx = ControlCtx { site, world: None };
                        let applied = handler(args, result, &mut ctx);
                        spawned = ctx.site.spawned.take();
                        applied
                    }
                    Entry::Destroy(handler) => {
                        let mut ctx = DestroyCtx { site, world: None };
                        let applied = handler(args, result, &mut ctx);
                        spawned = ctx.site.spawned.take();
                        applied
                    }
                    _ => Err(crate::gate::internal()),
                };
                task.envelope.spawned = spawned;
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
    fn park(&self, slot: &JobSlot, task: JobTask, paused: bool) -> JobPoll {
        if let Err(task) = slot.parked.push(task) {
            // The one place is the job's own: a second task of the same job cannot be.
            drop(task);
            return JobPoll::Parked;
        }
        // Read again once kept: a resume or a wake that came between the decision and the
        // keeping found nothing to take, and takes it now.
        let resumed = paused && !slot.pause.load(Ordering::Acquire);
        let woken = !paused
            && slot.storage_woken.load(Ordering::Acquire)
            && !slot.pause.load(Ordering::Acquire);
        if (resumed || woken)
            && let Some(task) = slot.parked.pop()
        {
            if resumed {
                slot.state.store(JobState::Running as u8, Ordering::Release);
            }
            return JobPoll::Continue(task);
        }
        JobPoll::Parked
    }

    /// The end of a job whose command applies it at a boundary: its envelope goes, with
    /// what the job made, into the queue of its track as an internal continuation; the job
    /// is finished only once applied. A full queue is tried again at the next step.
    fn post_job_end(&self, slot: &JobSlot, task: JobTask) -> JobPoll {
        let JobTask {
            decl,
            mut envelope,
            control,
            priority,
        } = task;
        envelope.kind = crate::envelope::CallKind::JobEnd;
        envelope.status = Status::Pending;
        let queue = if decl.scope == crate::decl::Scope::Global {
            Some(&self.global_queue)
        } else {
            self.track(envelope.track).map(|inbound| &inbound.inbound)
        };
        let Some(queue) = queue else {
            envelope.fail(crate::gate::unknown_track(envelope.track));
            let task = JobTask {
                decl,
                envelope,
                control,
                priority,
            };
            self.finish_job(slot, task, JobState::Failed);
            return JobPoll::Done;
        };
        match queue.push(envelope) {
            Ok(()) => {
                self.wake();
                JobPoll::Parked
            }
            Err(envelope) => {
                // The queue is full: the job sleeps until the next boundary of the track,
                // never a turn for nothing.
                let track = if decl.scope == crate::decl::Scope::Global {
                    crate::gate::MAIN_TRACK
                } else {
                    envelope.track
                };
                let next = self
                    .track(track)
                    .map_or(0, |inbound| inbound.next_tick.load(Ordering::Acquire));
                let job = control.id;
                let task = JobTask {
                    decl,
                    envelope,
                    control,
                    priority,
                };
                // Only a wake that comes from now on takes it again: an old one is spent.
                slot.storage_woken.store(false, Ordering::Release);
                if self.sleep_until(job, track, t3dd_base::TickIndex(next)) {
                    return self.park(slot, task, false);
                }
                JobPoll::Continue(task)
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
        slot.progress.store(PERMILLE_DONE, Ordering::Release);
        self.keep_job_error(slot, envelope);
        let state = if envelope.status == Status::Failed {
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
                [state as u64, 0],
            );
        }
    }

    /// Goes on as a job with a call whose handler reached files on a thread of a frame: the
    /// handler runs again in the job, from its start, with a fresh result.
    pub(crate) fn continue_as_job(&self, envelope: &mut Envelope, decl: &'static CommandDecl) {
        envelope.result = decl.result.default_value.map(|make| make());
        envelope.warnings = Warnings::default();
        self.start_job(envelope, decl, 0);
    }

    fn finish_job(&self, slot: &JobSlot, mut task: JobTask, state: JobState) {
        // What a resume marked or reserved and did not start goes back, in memory: the
        // storage was left at its last step, through its log.
        if let Some(housekeeping) = task.control.housekeeping.take() {
            for path in &housekeeping.chosen {
                self.unmark_resuming(path);
            }
        }
        if let Some(spawned) = task.envelope.spawned.take() {
            if let Some(path) = &spawned.marked {
                self.unmark_resuming(path);
                self.leave_adopted(&folder_token(path));
            }
            self.free_reserved(Some(spawned));
        }
        self.scripts.close_job(task.control.id);
        self.job_event(
            true,
            task.control.id,
            task.control.invocation,
            task.control.track,
            [state as u64, 0],
        );
        task.envelope.args = None;
        slot.progress.store(PERMILLE_DONE, Ordering::Release);
        self.keep_job_error(slot, &task.envelope);
        if task.control.answers_pending && state == JobState::Finished {
            // It reran a call whose answer (`pending`) its caller has already, and whose
            // result comes by the job it started: kept for `job.status`, never sent twice.
            slot.keep_outcome(task.control.id, Box::new(task.envelope.duplicate()));
            self.end_job(slot, state);
            return;
        }
        self.end_job(slot, state);
        self.deliver(task.envelope);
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
                seq: self
                    .counters
                    .job_invocations
                    .fetch_add(1, Ordering::Relaxed)
                    .wrapping_add(1),
            },
        }
    }

    /// Keeps the final envelope of a job as the endpoint takes it out: off every frame.
    pub(crate) fn keep_job_outcome(&self, envelope: &Envelope) {
        if envelope.status == Status::Pending {
            return;
        }
        if let Some(job) = envelope.job
            && let Some(slot) = self.jobs.slot(job)
            && JobState::from_word(slot.state.load(Ordering::Acquire)).is_over()
        {
            slot.keep_outcome(job, Box::new(envelope.duplicate()));
            // A `job.wait` that waits for this result answers now.
            self.wake();
        }
    }

    /// Sets the code of the failure of `envelope` on its place, in one atomic word: read by
    /// `job.status` without a lock.
    fn keep_job_error(&self, slot: &JobSlot, envelope: &Envelope) {
        let rank = envelope
            .error_code()
            .map_or(u32::MAX, |code| self.code_rank(code));
        slot.error_rank.store(rank, Ordering::Release);
    }

    /// The code of the failure of an ended job, read without a lock.
    fn job_error(&self, id: JobId) -> Option<t3dd_base::ErrorCode> {
        let rank = self.jobs.slot(id)?.error_rank.load(Ordering::Acquire);
        self.error_codes.get(usize::try_from(rank).ok()?).copied()
    }

    /// Whether the final envelope of `job` is kept.
    fn has_job_outcome(&self, job: JobId) -> bool {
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

    /// Asks a job to stop: `true` when it was still running, `false` when it had ended.
    pub fn cancel_job(&self, id: JobId) -> Result<bool, CommandError> {
        let slot = self.jobs.slot(id).ok_or_else(unknown_job)?;
        let state = JobState::from_word(slot.state.load(Ordering::Acquire));
        if state.is_over() || state == JobState::Finishing {
            return Ok(false);
        }
        slot.cancel.store(true, Ordering::Release);
        // A job parked goes back to the runner: its own last step ends it, its storage
        // through its log; nothing touches the storage on this thread.
        if let Some(task) = slot.parked.pop() {
            slot.state.store(JobState::Running as u8, Ordering::Release);
            self.spawn_or_fail(slot, task);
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

    /// Resumes a paused job.
    pub fn resume_job(&self, id: JobId) -> Result<JobState, CommandError> {
        let slot = self.jobs.slot(id).ok_or_else(unknown_job)?;
        slot.pause.store(false, Ordering::Release);
        if let Some(task) = slot.parked.pop() {
            slot.state.store(JobState::Running as u8, Ordering::Release);
            self.spawn_or_fail(slot, task);
        }
        Ok(JobState::from_word(slot.state.load(Ordering::Acquire)))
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
            "{}/{}/{born:016x}-{id}{CHECKPOINT_SUFFIX}",
            self.checkpoint_token, command.name,
        );
        StoragePath::new(StorageRoot::Checkpoint, &name)
            .ok_or_else(|| built(codes::INVALID_ARGUMENTS, name))
    }

    /// Claims `path` for a resume of this registry, in one hold of the table: its folder
    /// its own, adopted already, or adopted now (its lock taken, free: its registry is
    /// gone), and the point marked. Never a folder given back between its adoption and the
    /// mark. `busy` when the folder's registry lives, when the point is of a job of this
    /// registry that lives, or when another call of this registry holds it.
    fn claim_for_resume(&self, path: &StoragePath) -> Result<(), CommandError> {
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
        } else if !folders.adopted.iter().any(|(held, _)| *held == token) {
            let Some(lock) = self
                .storage()
                .try_lock(&folder_lock_path(&token)?)
                .map_err(persist::io)?
            else {
                return Err(busy(
                    "the registry that wrote this checkpoint still runs; it resumes its own",
                ));
            };
            folders.adopted.push((token, lock));
        }
        folders.resuming.push(path.clone());
        Ok(())
    }

    /// The lock of the adopted folder `token`, taken out of the table once no checkpoint
    /// of it is held by this registry; `None` otherwise (or not adopted).
    fn adoption_to_give_back(&self, token: &str) -> Option<persist::StorageLock> {
        // A table poisoned by a panic elsewhere still gives the folder back.
        let mut folders = self
            .checkpoint_folders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let held = folders
            .resuming
            .iter()
            .chain(&folders.unerased)
            .any(|path| folder_token(path) == token);
        if held {
            return None;
        }
        let rank = folders
            .adopted
            .iter()
            .position(|(adopted, _)| adopted == token)?;
        Some(folders.adopted.swap_remove(rank).1)
    }

    /// Gives an adopted folder back, in memory only (the end of a call that failed): its
    /// lock goes, its files stay.
    fn leave_adopted(&self, token: &str) {
        drop(self.adoption_to_give_back(token));
    }

    /// Gives an adopted folder back at the end of a resume: when it holds no checkpoint at
    /// all, whatever the command, it goes, its lock file erased while the lock is held;
    /// then the lock goes. Waiting on the storage, the folder stays adopted for the next run.
    fn give_adopted_back(
        &self,
        files: &mut StorageCalls<'_>,
        token: &str,
    ) -> Result<(), CommandError> {
        if token == self.checkpoint_token {
            return Ok(());
        }
        let Some(lock) = self.adoption_to_give_back(token) else {
            return Ok(());
        };
        match self.erase_folder_if_empty(files, token) {
            Err(error) if error.code() == codes::STORAGE_WAITING => {
                self.keep_adopted(token, lock)?;
                Err(error)
            }
            other => {
                drop(lock);
                other.map(|_| ())
            }
        }
    }

    /// Erases the folder `token` when it holds no checkpoint at all, whatever the command:
    /// its empty folders, then its lock file. Its lock is held by the caller. `true` when
    /// erased.
    fn erase_folder_if_empty(
        &self,
        files: &mut StorageCalls<'_>,
        token: &str,
    ) -> Result<bool, CommandError> {
        let folder = StoragePath::new(StorageRoot::Checkpoint, token)
            .ok_or_else(|| built(codes::INVALID_ARGUMENTS, token.to_owned()))?;
        let commands = files.list_folders(&folder).map_err(persist::io)?;
        let mut inner = Vec::with_capacity(commands.len());
        for command in &commands {
            let Some(path) = folder.join(command) else {
                continue;
            };
            if files
                .list(&path)
                .map_err(persist::io)?
                .iter()
                .any(|name| name.ends_with(CHECKPOINT_SUFFIX))
            {
                return Ok(false);
            }
            inner.push(path);
        }
        // A folder that still holds a file of another kind (a write cut halfway) stays;
        // its lock file goes all the same: nothing in it is resumable.
        for path in inner.iter().chain(core::iter::once(&folder)) {
            match files.remove_folder(path) {
                Err(error) if error.waiting => return Err(persist::io(error)),
                _ => {}
            }
        }
        match files.remove(&folder_lock_path(token)?) {
            Err(error) if !error.not_found => Err(persist::io(error)),
            _ => Ok(true),
        }
    }

    /// What a harvest takes among the files `names` at the root `root`: the free lock files
    /// of folders of registries gone (none adopted by this registry, nor its own), and the
    /// free files a death left made aside at a freeze; each lock taken and kept.
    fn choose_harvest(&self, names: &[String], root: &StoragePath) -> Harvest {
        let mut harvest = Harvest::default();
        for name in names {
            let Some(path) = root.join(name) else {
                continue;
            };
            if let Some(token) = name.strip_suffix(FOLDER_LOCK_SUFFIX) {
                let adopted = self
                    .checkpoint_folders
                    .lock()
                    .is_ok_and(|folders| folders.adopted.iter().any(|(held, _)| held == token));
                if token == self.checkpoint_token || !is_folder_token(token) || adopted {
                    continue;
                }
                if let Ok(Some(lock)) = self.storage().try_lock(&path) {
                    harvest.folders.push((token.to_owned(), lock));
                }
            } else if name.ends_with(FOLDER_ASIDE_SUFFIX)
                && name.contains(FOLDER_LOCK_SUFFIX)
                && let Ok(Some(lock)) = self.storage().try_lock(&path)
            {
                harvest.aside.push((path, lock));
            }
        }
        harvest
    }

    /// Harvests what was chosen, each lock still held: a folder with no checkpoint erased,
    /// its lock file last; a file made aside erased. Best effort: what fails now is left to
    /// the next harvest; only a wait on the storage stops it.
    fn apply_harvest(
        &self,
        files: &mut StorageCalls<'_>,
        harvest: &Harvest,
    ) -> Result<(), CommandError> {
        for (token, _) in &harvest.folders {
            match self.erase_folder_if_empty(files, token) {
                Err(error) if error.code() == codes::STORAGE_WAITING => return Err(error),
                _ => {}
            }
        }
        for (path, _) in &harvest.aside {
            if let Err(error) = files.remove(path)
                && error.waiting
            {
                return Err(persist::io(error));
            }
        }
        Ok(())
    }

    /// Harvests at the freeze, at once: what the storage cannot do now is left to the next.
    pub(crate) fn harvest_at_freeze(&self) {
        let mut files = StorageCalls::immediate(self.storage());
        let Ok(root) = folder_lock_path(&self.checkpoint_token).map(|path| path.folder()) else {
            return;
        };
        let Ok(names) = files.list(&root) else {
            return;
        };
        let harvest = self.choose_harvest(&names, &root);
        let _left = self.apply_harvest(&mut files, &harvest);
    }

    /// The end of a registry: its folder with no checkpoint goes, its lock file erased
    /// while held; then its lock goes. At once: what the storage cannot do now is left to
    /// a later harvest.
    pub(crate) fn close_checkpoint_folder(&self) {
        let own = self
            .checkpoint_folders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .own
            .take();
        let Some(lock) = own else {
            return;
        };
        let mut files = StorageCalls::immediate(self.storage());
        let _left = self.erase_folder_if_empty(&mut files, &self.checkpoint_token);
        drop(lock);
    }

    /// Puts the lock of an adopted folder back in the table.
    fn keep_adopted(&self, token: &str, lock: persist::StorageLock) -> Result<(), CommandError> {
        self.checkpoint_folders
            .lock()
            .map_err(|_| crate::gate::internal())?
            .adopted
            .push((token.to_owned(), lock));
        Ok(())
    }

    /// Gives the mark of a resume back.
    fn unmark_resuming(&self, path: &StoragePath) {
        if let Ok(mut folders) = self.checkpoint_folders.lock() {
            folders.resuming.retain(|marked| marked != path);
        }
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
            "{CHECKPOINT_FORMAT}\ncommand\t{}\ncatalog\t{}\nproject\t{:016x}\nstage\t{stage}\nargs\t{}\n\n",
            command.name,
            self.fingerprint(),
            self.host.project_fingerprint,
            String::from_utf8_lossy(&control.args_json),
        )
        .into_bytes();
        bytes.extend_from_slice(state);
        let options = self.persist_options();
        // Its own from the moment it is written: its last step erases it.
        control.checkpoint = Some(path.clone());
        let mut files = StorageCalls::new(self.storage(), &mut control.storage);
        persist::replace_files(
            &mut files,
            &[FileWrite {
                path: &path,
                bytes: &bytes,
            }],
            &options,
        )?;
        // Decided once, at the first run that reaches it; done by the log, each run asking
        // the same operations.
        if control.housekeeping.is_none()
            && let Some(folder) = path.parent()
        {
            let chosen = self.choose_old_checkpoints(&mut files, &folder, &path)?;
            let root = folder_lock_path(&self.checkpoint_token)?.folder();
            let names = match files.list(&root) {
                Err(error) if error.waiting => {
                    for old in &chosen {
                        self.unmark_resuming(old);
                    }
                    return Err(persist::io(error));
                }
                other => other.unwrap_or_default(),
            };
            control.housekeeping = Some(Box::new(Housekeeping {
                chosen,
                harvested: self.choose_harvest(&names, &root),
            }));
        }
        if let Some(housekeeping) = &control.housekeeping {
            // Best effort: what fails now is tried again by the next.
            for old in &housekeeping.chosen {
                if let Err(error) = files.remove(old)
                    && error.waiting
                {
                    return Err(persist::io(error));
                }
            }
            self.apply_harvest(&mut files, &housekeeping.harvested)?;
        }
        if let Some(housekeeping) = control.housekeeping.take() {
            for old in &housekeeping.chosen {
                self.unmark_resuming(old);
            }
        }
        Ok(())
    }

    /// The housekeeping of the folder of a command, in the folder of this registry, after
    /// `path` is written: at most `job.checkpoint_kept` points, the oldest going first;
    /// never one a resume holds nor one of a job that lives. Chosen and marked under the
    /// lock a resume marks under: a point a resume holds is never chosen, a point chosen is
    /// never resumed.
    fn choose_old_checkpoints(
        &self,
        files: &mut StorageCalls<'_>,
        folder: &StoragePath,
        path: &StoragePath,
    ) -> Result<Vec<StoragePath>, CommandError> {
        let kept = usize::try_from(LiveSettings::get(&self.live.job_checkpoint_kept))
            .unwrap_or(usize::MAX)
            .max(1);
        let mut names: Vec<StoragePath> = files
            .list(folder)
            .map_err(persist::io)?
            .iter()
            .filter(|name| name.ends_with(CHECKPOINT_SUFFIX) && *name != path.file_name())
            .filter_map(|name| folder.join(name))
            .filter(|old| !self.checkpoint_of_living_job(old))
            .collect();
        // Oldest first: the names begin with their birth.
        names.sort_unstable_by(|first, second| first.file_name().cmp(second.file_name()));
        let extra = (names.len() + 1).saturating_sub(kept);
        let mut folders = self
            .checkpoint_folders
            .lock()
            .map_err(|_| crate::gate::internal())?;
        let chosen: Vec<StoragePath> = names
            .into_iter()
            .filter(|old| !folders.holds(old))
            .take(extra)
            .collect();
        folders.resuming.extend(chosen.iter().cloned());
        Ok(chosen)
    }

    /// The checkpoints of the folder `token`, by command, with their paths.
    fn checkpoints_of(
        &self,
        files: &mut StorageCalls<'_>,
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
    /// folder and of the folders whose lock is free. A reading only: no folder adopted,
    /// nothing erased; none held by this registry nor of one of its jobs that lives.
    pub fn checkpoints(
        &self,
        files: &mut StorageCalls<'_>,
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
            // Free now: its registry is gone. Given back at once: only read.
            if self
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
        let split = bytes.windows(2).position(|pair| pair == b"\n\n")?;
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
        let stale = catalog != self.fingerprint().to_string()
            || project != format!("{:016x}", self.host.project_fingerprint);
        // What follows the header is the state: kept in place, never copied.
        bytes.drain(..split + 2);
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
    /// checkpoints; refused before any file otherwise.
    pub(crate) fn checkpoint_asked(&self, text: &str) -> Result<StoragePath, CommandError> {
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
        let known = self
            .find(command)
            .and_then(|id| self.decl(id))
            .is_some_and(|decl| decl.resumable == crate::decl::Resumable::Checkpoint);
        if !is_folder_token(token)
            || !known
            || name.len() <= CHECKPOINT_SUFFIX.len()
            || !name.ends_with(CHECKPOINT_SUFFIX)
        {
            return Err(refused());
        }
        StoragePath::new(StorageRoot::Checkpoint, text).ok_or_else(refused)
    }

    /// Resumes a job from a checkpoint after a relaunch (the life of a checkpoint, above):
    /// the folder must be this registry's, or one of a registry gone that this resume
    /// adopts (held: `busy`); the point is marked in the table (one at a time: `busy`) and
    /// the place of the job taken (a table full touches nothing); then the point is read,
    /// the job started, the point erased, an adopted folder given back. Refused, stale or
    /// unreadable before the start, the mark goes and the file never moved; a death leaves
    /// the point. `spawned` keeps where the resume stands from one run of the call to the
    /// next: the job starts once.
    pub(crate) fn resume_checkpoint(
        &self,
        files: &mut StorageCalls<'_>,
        path: &StoragePath,
        envelope: &mut Envelope,
        spawned: &mut crate::envelope::SpawnedCall,
    ) -> Result<(), CommandError> {
        use crate::envelope::ResumeStep;
        let token = folder_token(path);
        if spawned.marked.as_ref() != Some(path) {
            self.claim_for_resume(path)?;
            spawned.marked = Some(path.clone());
        }
        if spawned.resume == ResumeStep::Start {
            spawned.resume = ResumeStep::Reserved(self.reserve_job()?);
        }
        let (decl, stage, state) = self.ready_to_resume(files, path, envelope)?;
        if let ResumeStep::Reserved(_) = spawned.resume {
            let ResumeStep::Reserved(place) =
                core::mem::replace(&mut spawned.resume, ResumeStep::Start)
            else {
                return Err(crate::gate::internal());
            };
            spawned.resume = match self.launch_reserved(envelope, decl, place, (stage, state)) {
                Ok(()) => ResumeStep::Started(envelope.job.ok_or_else(crate::gate::internal)?),
                Err(_) => ResumeStep::Refused(
                    envelope
                        .error
                        .as_ref()
                        .map_or(codes::UNAVAILABLE, CommandError::code),
                ),
            };
        }
        match spawned.resume {
            ResumeStep::Started(job) => {
                envelope.status = Status::Pending;
                envelope.job = Some(job);
                // Started: the point goes, then the mark. Not erasable, it stays marked for
                // the life of the registry, and the call says so.
                match files.remove(path) {
                    Err(error) if error.waiting => return Err(persist::io(error)),
                    Err(error) if !error.not_found => {
                        self.mark_unerased(path);
                        spawned.marked = None;
                        envelope.warnings.push(codes::IO_FAILED);
                        return Ok(());
                    }
                    _ => {}
                }
                self.unmark_resuming(path);
                spawned.marked = None;
                self.give_back_or_warn(files, &token, envelope)
            }
            ResumeStep::Refused(code) => {
                self.unmark_resuming(path);
                spawned.marked = None;
                self.give_back_or_warn(files, &token, envelope)?;
                Err(CommandError::new(
                    code,
                    t3dd_base::message!("the runner refused the job of this checkpoint; the checkpoint is kept"; hint_command = "job.resume"),
                ))
            }
            ResumeStep::Start | ResumeStep::Reserved(_) => Err(crate::gate::internal()),
        }
    }

    /// Gives an adopted folder back once the job started or was refused: an error is a
    /// warning of the call, never its error; a wait on the storage runs the call again.
    fn give_back_or_warn(
        &self,
        files: &mut StorageCalls<'_>,
        token: &str,
        envelope: &mut Envelope,
    ) -> Result<(), CommandError> {
        match self.give_adopted_back(files, token) {
            Err(error) if error.code() == codes::STORAGE_WAITING => Err(error),
            Err(_) => {
                envelope.warnings.push(codes::IO_FAILED);
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// A checkpoint read: its command, its stage and its state, its envelope filled; its
    /// own reason when it cannot resume (stale, unreadable).
    fn ready_to_resume(
        &self,
        files: &mut StorageCalls<'_>,
        path: &StoragePath,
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
        if checkpoint.stale {
            return Err(CommandError::new(
                codes::CHECKPOINT_STALE,
                t3dd_base::message!("the catalogue changed since this checkpoint: it cannot resume"; hint_command = "job.list"),
            ));
        }
        let id = self
            .find(&checkpoint.command)
            .ok_or_else(|| self.unknown(&checkpoint.command))?;
        let decl = self
            .decl(id)
            .ok_or_else(|| self.unknown(&checkpoint.command))?;
        envelope.command = Some(id);
        envelope.args = Some(crate::gate::read_args(decl, &args)?);
        envelope.result = Some((decl
            .result
            .default_value
            .ok_or_else(crate::gate::internal)?)());
        Ok((decl, checkpoint.stage, state))
    }

    /// The options of a `persist` write, from the settings.
    pub(crate) fn persist_options(&self) -> PersistOptions {
        PersistOptions {
            sync: self.live.persist_sync(),
            backups_kept: LiveSettings::get(&self.live.persist_backups_kept),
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

    /// Collects the operations of storage that ended and takes their jobs again: what the
    /// host calls when the backend wakes it (and the service lot at each pass). Never
    /// blocks. The number of jobs taken again.
    pub fn service_storage(&self) -> usize {
        self.service_refused();
        let mut taken = 0;
        self.storage().woken(&mut |wake| {
            if let Some(id) = job_of(wake)
                && self.wake_job(id)
            {
                taken += 1;
            }
        });
        taken
    }

    /// Puts `job` asleep until the step `tick` of the main track; `false` when the table of
    /// sleepers is full (the job is then taken again at once).
    pub(crate) fn sleep_until(
        &self,
        job: JobId,
        track: TrackId,
        tick: t3dd_base::TickIndex,
    ) -> bool {
        self.sleepers.push((job, track, tick.0)).is_ok()
    }

    /// Wakes the jobs asleep until `tick` of `track` or before: what the boundary of a
    /// track does. Never allocates; the others go back to sleep.
    pub(crate) fn wake_sleepers(&self, track: TrackId, tick: t3dd_base::TickIndex) {
        for _ in 0..self.sleepers.len() {
            let Some((job, on, due)) = self.sleepers.pop() else {
                break;
            };
            if on == track && due <= tick.0 {
                self.wake_job(job);
            } else if let Err(back) = self.sleepers.push((job, on, due)) {
                self.wake_job(back.0);
            }
        }
    }

    /// Gives a job taken again to the runner (its callers made sure there is one). Refused,
    /// the job goes to the table of refusals: the service ends it off the frame
    /// (`service_storage`), since a wake may come from a boundary.
    fn spawn_or_fail(&self, slot: &JobSlot, task: JobTask) {
        // A job exists only once a runner is set (`start_job`), and a runner is never taken
        // back: the type alone asks for this branch, which never loses a job.
        let Some(runner) = self.runner.get() else {
            let mut task = task;
            task.envelope.fail(Registry::no_runner());
            self.close_off_runner(slot, task, JobState::Failed);
            return;
        };
        let Err(refused) = runner.spawn(task) else {
            return;
        };
        self.counters.lost_jobs.fetch_add(1, Ordering::Relaxed);
        if let Err(refused) = self.refused.push(refused) {
            // The table holds a place per job: never full; ended at once if it were.
            let SpawnRefused { mut task, error } = *refused;
            task.envelope.fail(error);
            self.close_off_runner(slot, task, JobState::Failed);
        }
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
            let SpawnRefused { mut task, error } = *refused;
            let Some(slot) = self.jobs.slot(task.control.id) else {
                continue;
            };
            task.envelope.fail(error);
            self.close_off_runner(slot, task, JobState::Failed);
            ended += 1;
        }
        ended
    }

    /// Takes a parked job again: what it waited on came. `true` when it was parked.
    pub(crate) fn wake_job(&self, id: JobId) -> bool {
        let Some(slot) = self.jobs.slot(id) else {
            return false;
        };
        slot.storage_woken.store(true, Ordering::Release);
        let Some(task) = slot.parked.pop() else {
            return false;
        };
        self.spawn_or_fail(slot, task);
        true
    }

    /// Answers the waits of `source` whose job ended, whose events came, or whose deadline
    /// passed: never a blocked thread.
    pub fn service_waits(&self, source: &mut crate::endpoint::CallSource) -> Vec<Box<Envelope>> {
        let now = self.clock.now().0;
        let mut answered = Vec::new();
        self.service_confirmations(source, &mut answered);
        let (origin, author) = (source.origin, source.author);
        let answer = |invocation, status| {
            let mut envelope = Box::new(Envelope::new(
                invocation,
                crate::gate::MAIN_TRACK,
                origin,
                author,
            ));
            envelope.status = status;
            envelope
        };
        source.waits.retain(|waiting| {
            let late = now >= waiting.deadline_ns;
            match &waiting.on {
                WaitOn::Job { job, report } => {
                    // A report waits for the result kept, not only for the end.
                    let over = self.job_info(*job).is_none_or(|info| {
                        info.state.is_over() && (!*report || self.has_job_outcome(*job))
                    });
                    if over && !report {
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
                WaitOn::Events {
                    topics,
                    after,
                    limit,
                } => {
                    // Nothing numbered past what it read: it sleeps on, reading nothing.
                    if !late && self.events_level() <= *after {
                        return true;
                    }
                    let read = self.read_events(topics, *after, *limit);
                    if read.events.is_empty() && read.gaps.is_empty() && !late {
                        return true;
                    }
                    let mut envelope = answer(waiting.invocation, Status::Done);
                    envelope.result = Some(Box::new(crate::commands::event_page(self, read)));
                    answered.push(envelope);
                    false
                }
            }
        });
        answered
    }

    /// Registers a wait of `source`: `false` when its table is full
    /// (`link.max_waiting_calls`).
    pub(crate) fn register_wait(
        &self,
        source: &mut crate::endpoint::CallSource,
        invocation: InvocationId,
        deadline_ns: u64,
        on: WaitOn,
    ) -> bool {
        let max = usize::try_from(LiveSettings::get(&self.live.max_waiting_calls)).unwrap_or(0);
        if source.waits.len() >= max {
            return false;
        }
        source.waits.push(Waiting {
            invocation,
            deadline_ns,
            on,
        });
        true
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
        if !self.host.caller_may_wait || wait_ms == 0 {
            return None;
        }
        let bounded = wait_ms.min(LiveSettings::get(most));
        (bounded > 0).then(|| self.clock.now().0 + u64::from(bounded) * NS_PER_MS)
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
                .and_then(|info| self.decl(crate::decl::CommandId(info.command)))
                .map_or_else(String::new, |decl| decl.name.to_owned()),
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
                        .or_else(|| outcome.as_ref().and_then(Envelope::error_code))
                })
                .map_or_else(String::new, |code| code.as_str().to_owned()),
            result: outcome.map_or_else(String::new, |envelope| envelope.to_json(self)),
            stopped: false,
        }
    }
}

/// Thousandths of a finished job.
const PERMILLE_DONE: u32 = 1000;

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

/// The wake word of a job: its handle, generation above index.
fn wake_of(id: JobId) -> StorageWake {
    let raw = id.raw();
    StorageWake((u64::from(raw.generation().get()) << 32) | u64::from(raw.index()))
}

/// The job of a wake word.
fn job_of(wake: StorageWake) -> Option<JobId> {
    let index = u32::try_from(wake.0 & u64::from(u32::MAX)).ok()?;
    let generation = NonZeroU32::new(u32::try_from(wake.0 >> 32).ok()?)?;
    Some(JobId::from_raw(RawHandle::new(index, generation)))
}
