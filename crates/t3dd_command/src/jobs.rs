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
    outcome: BoundedQueue<Box<Envelope>>,
}

impl JobSlot {
    /// Keeps `envelope` as the final envelope of the job, in place of the one kept before.
    fn keep_outcome(&self, envelope: Box<Envelope>) {
        drop(self.outcome.pop());
        if let Err(envelope) = self.outcome.push(envelope) {
            drop(envelope);
        }
    }
}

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
                    outcome: BoundedQueue::new(core::num::NonZeroUsize::MIN),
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
                if state == JobState::Free {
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
                .compare_exchange(
                    current,
                    JobState::Running as u8,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_err()
            {
                continue;
            }
            drop(slot.outcome.pop());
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
    /// `Registry::step_job` until it is over.
    fn spawn(&self, job: JobTask) -> Result<(), CommandError>;
}

/// A wait of a caller on a job, served by its endpoint without blocking a thread.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Waiting {
    /// The call that waits.
    pub invocation: InvocationId,
    /// The job.
    pub job: JobId,
    /// When it answers anyway, on the monotonic clock of the registry.
    pub deadline_ns: u64,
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

/// The format of a checkpoint.
const CHECKPOINT_FORMAT: &str = "t3dd.job-checkpoint.v1";

/// The suffix of a checkpoint.
const CHECKPOINT_SUFFIX: &str = ".ckpt";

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
        let Some(runner) = self.runner.get() else {
            envelope.fail(Registry::no_runner());
            return;
        };
        let kept = LiveSettings::get(&self.live.job_finished_kept);
        let max_running = LiveSettings::get(&self.live.job_max_running);
        let Some(id) = self.jobs.claim(kept, max_running) else {
            envelope.fail(self.busy());
            return;
        };
        if let (Some(slot), Some(command)) = (self.jobs.slot(id), envelope.command) {
            slot.command.store(command.0, Ordering::Release);
        }
        let args_json = envelope
            .args
            .as_deref()
            .map(|args| serde_json::to_vec(&t3dd_reflect::ValueToSerde(args)).unwrap_or_default())
            .unwrap_or_default();
        let job_envelope = Box::new(Envelope {
            invocation: envelope.invocation,
            command: envelope.command,
            status: Status::Pending,
            result: envelope.result.take(),
            error: None,
            track: envelope.track,
            applied_at_tick: None,
            stamp: None,
            late_by: 0,
            undo: None,
            job: Some(id),
            dry_run: false,
            warnings: Warnings::default(),
            events_after: 0,
            request_key: envelope.request_key.clone(),
            args: envelope.args.take(),
            origin: envelope.origin,
            author: envelope.author,
            group: envelope.group,
            kind: envelope.kind,
            args_ref: envelope.args_ref,
        });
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
            },
            priority: decl.priority,
        };
        envelope.status = Status::Pending;
        envelope.job = Some(id);
        if let Err(error) = runner.spawn(task) {
            if let Some(slot) = self.jobs.slot(id) {
                self.end_job(slot, JobState::Failed);
            }
            envelope.status = Status::Failed;
            envelope.error = Some(error);
        }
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
        if slot.cancel.load(Ordering::Acquire) {
            task.envelope.fail(cancelled());
            self.finish_job(slot, task, JobState::Cancelled);
            return JobPoll::Done;
        }
        if slot.pause.load(Ordering::Acquire) {
            slot.state.store(JobState::Paused as u8, Ordering::Release);
            return self.park(slot, task);
        }
        let (Some(args), Some(mut result)) =
            (task.envelope.args.take(), task.envelope.result.take())
        else {
            task.envelope.fail(crate::gate::internal());
            self.finish_job(slot, task, JobState::Failed);
            return JobPoll::Done;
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
            return self.park(slot, task);
        }
        task.control.storage.clear();
        for code in warnings.codes() {
            task.envelope.warnings.push(*code);
        }
        match outcome {
            Ok(JobStep::Continue) if task.control.sleeping => {
                task.control.sleeping = false;
                self.park(slot, task)
            }
            Ok(JobStep::Continue) => JobPoll::Continue(task),
            Ok(JobStep::Done) if task.decl.apply.is_some() => {
                task.control.ending = true;
                slot.state
                    .store(JobState::Finishing as u8, Ordering::Release);
                self.post_job_end(slot, task)
            }
            Ok(JobStep::Done) => {
                if task.envelope.status == Status::Pending {
                    task.envelope.status = Status::Done;
                }
                self.finish_job(slot, task, JobState::Finished);
                JobPoll::Done
            }
            Err(error) => {
                task.envelope.fail(error);
                self.finish_job(slot, task, JobState::Failed);
                JobPoll::Done
            }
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
        let mut unchanged = false;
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
                    JobStep::Done
                })
            }
        };
        if unchanged {
            task.envelope.status = Status::Unchanged;
        }
        outcome
    }

    /// Keeps a job until it is taken again: by `job.resume`, or by the service of storage
    /// when the operation it waits on ends. A wake that came while it parked takes it again
    /// at once.
    fn park(&self, slot: &JobSlot, task: JobTask) -> JobPoll {
        if let Err(task) = slot.parked.push(task) {
            drop(task);
            return JobPoll::Parked;
        }
        if slot.storage_woken.load(Ordering::Acquire)
            && !slot.pause.load(Ordering::Acquire)
            && let Some(task) = slot.parked.pop()
        {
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
            Err(envelope) => JobPoll::Continue(JobTask {
                decl,
                envelope,
                control,
                priority,
            }),
        }
    }

    /// The end of a job applied at the boundary of its track: its outcome kept for
    /// `job.wait`, its state set. The boundary puts the envelope out.
    pub(crate) fn job_applied(&self, envelope: &Envelope) {
        let Some(slot) = envelope.job.and_then(|id| self.jobs.slot(id)) else {
            return;
        };
        slot.progress.store(PERMILLE_DONE, Ordering::Release);
        slot.keep_outcome(Box::new(envelope.duplicate()));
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
        slot.keep_outcome(Box::new(task.envelope.duplicate()));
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

    /// The final envelope of a finished job, for `job.wait`.
    pub(crate) fn job_outcome(&self, id: JobId) -> Option<Envelope> {
        let slot = self.jobs.slot(id)?;
        let envelope = slot.outcome.pop()?;
        let copy = envelope.duplicate();
        if let Err(back) = slot.outcome.push(envelope) {
            drop(back);
        }
        Some(copy)
    }

    /// Asks a job to stop: `true` when it was still running, `false` when it had ended.
    pub fn cancel_job(&self, id: JobId) -> Result<bool, CommandError> {
        let slot = self.jobs.slot(id).ok_or_else(unknown_job)?;
        let state = JobState::from_word(slot.state.load(Ordering::Acquire));
        if state.is_over() || state == JobState::Finishing {
            return Ok(false);
        }
        slot.cancel.store(true, Ordering::Release);
        if let Some(mut task) = slot.parked.pop() {
            task.envelope.fail(cancelled());
            self.finish_job(slot, task, JobState::Cancelled);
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
            let runner = self.runner.get().ok_or_else(Registry::no_runner)?;
            runner.spawn(task)?;
        }
        Ok(JobState::from_word(slot.state.load(Ordering::Acquire)))
    }

    /// Writes a checkpoint of a job: the stage done and the bytes of what it made.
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
        let name = format!(
            "{}/{}{CHECKPOINT_SUFFIX}",
            command.name,
            control.id.raw().index()
        );
        let path = StoragePath::new(StorageRoot::Checkpoint, &name)
            .ok_or_else(|| built(codes::INVALID_ARGUMENTS, name.clone()))?;
        let mut bytes = format!(
            "{CHECKPOINT_FORMAT}\ncommand\t{}\ncatalog\t{}\nstage\t{stage}\nargs\t{}\n\n",
            command.name,
            self.fingerprint(),
            String::from_utf8_lossy(&control.args_json),
        )
        .into_bytes();
        bytes.extend_from_slice(state);
        let options = self.persist_options();
        persist::replace_files(
            &mut StorageCalls::new(self.storage(), &mut control.storage),
            &[FileWrite {
                path: &path,
                bytes: &bytes,
            }],
            &options,
        )?;
        Ok(())
    }

    /// The checkpoints found, with whether each is stale.
    pub fn checkpoints(
        &self,
        files: &mut StorageCalls<'_>,
    ) -> Result<Vec<Checkpoint>, CommandError> {
        let mut found = Vec::new();
        for decl in self.decls() {
            if decl.resumable != crate::decl::Resumable::Checkpoint {
                continue;
            }
            let Some(folder) = StoragePath::new(StorageRoot::Checkpoint, decl.name) else {
                continue;
            };
            let names = files.list(&folder).map_err(persist::io)?;
            for name in names
                .iter()
                .filter(|name| name.ends_with(CHECKPOINT_SUFFIX))
            {
                let Some(path) = folder.join(name) else {
                    continue;
                };
                if let Some(checkpoint) = self.read_checkpoint(files, &path)? {
                    found.push(checkpoint.0);
                }
            }
        }
        Ok(found)
    }

    fn read_checkpoint(
        &self,
        files: &mut StorageCalls<'_>,
        path: &StoragePath,
    ) -> Result<Option<(Checkpoint, String, Vec<u8>)>, CommandError> {
        let mut bytes = files.read(path).map_err(persist::io)?;
        let Some(split) = bytes.windows(2).position(|pair| pair == b"\n\n") else {
            return Ok(None);
        };
        let header = String::from_utf8_lossy(&bytes[..split]);
        let mut lines = header.lines();
        if lines.next() != Some(CHECKPOINT_FORMAT) {
            return Ok(None);
        }
        let mut field = |key: &str| {
            lines
                .next()
                .and_then(|line| line.strip_prefix(key))
                .and_then(|rest| rest.strip_prefix('\t'))
                .map(str::to_owned)
        };
        let (Some(command), Some(catalog), Some(stage), Some(args)) = (
            field("command"),
            field("catalog"),
            field("stage"),
            field("args"),
        ) else {
            return Ok(None);
        };
        let stale = catalog != self.fingerprint().to_string();
        // What follows the header is the state: kept in place, never copied.
        bytes.drain(..split + 2);
        let state = bytes;
        Ok(Some((
            Checkpoint {
                path: path.clone(),
                command,
                stage: stage.parse().unwrap_or(0),
                stale,
            },
            args,
            state,
        )))
    }

    /// Resumes a job from a checkpoint after a relaunch: refused when the catalogue changed
    /// since (`job.checkpoint_stale`).
    pub(crate) fn resume_checkpoint(
        &self,
        files: &mut StorageCalls<'_>,
        path: &StoragePath,
        envelope: &mut Envelope,
    ) -> Result<(), CommandError> {
        let (checkpoint, args, state) = self
            .read_checkpoint(files, path)?
            .ok_or_else(|| built(codes::NOT_FOUND, format!("no checkpoint at {path}")))?;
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
        self.start_job_from(envelope, decl, (checkpoint.stage, state));
        Ok(())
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
    pub(crate) fn sleep_until(&self, job: JobId, tick: t3dd_base::TickIndex) -> bool {
        self.sleepers.push((job, tick.0)).is_ok()
    }

    /// Wakes the jobs asleep until `tick` or before: what the boundary of the main track
    /// does. Never allocates; the others go back to sleep.
    pub(crate) fn wake_sleepers(&self, tick: t3dd_base::TickIndex) {
        for _ in 0..self.sleepers.len() {
            let Some((job, due)) = self.sleepers.pop() else {
                break;
            };
            if due <= tick.0 {
                self.wake_job(job);
            } else if let Err(back) = self.sleepers.push((job, due)) {
                self.wake_job(back.0);
            }
        }
    }

    /// Takes a parked job again: what it waited on came. `true` when it was parked.
    pub(crate) fn wake_job(&self, id: JobId) -> bool {
        let Some(slot) = self.jobs.slot(id) else {
            return false;
        };
        slot.storage_woken.store(true, Ordering::Release);
        let Some(runner) = self.runner.get() else {
            return false;
        };
        let Some(task) = slot.parked.pop() else {
            return false;
        };
        if runner.spawn(task).is_err() {
            self.counters.lost_jobs.fetch_add(1, Ordering::Relaxed);
        }
        true
    }

    /// Answers the waits of `source` whose job ended or whose deadline passed: never a
    /// blocked thread.
    pub fn service_waits(&self, source: &mut crate::endpoint::CallSource) -> Vec<Box<Envelope>> {
        let now = self.clock.now().0;
        let mut answered = Vec::new();
        source.waits.retain(|waiting| {
            let over = self
                .job_info(waiting.job)
                .is_none_or(|info| info.state.is_over());
            if over || now >= waiting.deadline_ns {
                let mut envelope = Box::new(Envelope::new(
                    waiting.invocation,
                    crate::gate::MAIN_TRACK,
                    source.origin,
                    source.author,
                ));
                envelope.job = Some(waiting.job);
                envelope.status = Status::Done;
                envelope.result = Some(Box::new(self.job_report(waiting.job)));
                answered.push(envelope);
                false
            } else {
                true
            }
        });
        answered
    }

    /// The deadline of a wait of `wait_ms`, bounded by `job.wait_max_ms`; `None` when the
    /// caller may not wait (the main thread of a browser) or asked no wait.
    pub(crate) fn wait_deadline(&self, wait_ms: u32) -> Option<u64> {
        if !self.host.caller_may_wait || wait_ms == 0 {
            return None;
        }
        let bounded = wait_ms.min(LiveSettings::get(&self.live.job_wait_max_ms));
        Some(self.clock.now().0 + u64::from(bounded) * NS_PER_MS)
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
            error: outcome
                .as_ref()
                .and_then(Envelope::error_code)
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
