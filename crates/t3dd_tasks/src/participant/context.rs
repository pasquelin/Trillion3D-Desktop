//! What a task receives (§3.16, §4): the arena of its participant lent for the time it runs,
//! its participant, its band, its rank and version when it is a node of a graph, whether it
//! was cancelled, whether it should give the hand back; and the way to post more work as a
//! participant.

use core::sync::atomic::Ordering;

use t3dd_alloc::TaskScratch;
use t3dd_base::{NanoDuration, Nanos};

use super::post::{Placed, Poster, post};
use super::worker::run_inline;
use super::{Family, Occupant, ParticipantIndex, Shared, TaskError};
use crate::fixed::{PooledTask, TaskKind, TaskPayload, TaskTraits};
use crate::graph::SuspensionMark;
use crate::queue::Band;
use crate::timer::{TimerHandle, TimerSpec};

/// The rank of a node in the order of its graph, stable while its spec does not change
/// (§3.7); 0 for a task that is not a node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Default)]
pub struct NodeRank(pub u32);

/// What a task receives while it runs.
pub struct TaskContext<'t> {
    pub(crate) shared: &'t Shared,
    pub(crate) participant: usize,
    pub(crate) band: Band,
    pub(crate) scratch: &'t TaskScratch<'t>,
    /// The slot of the reserve, for a task of the reserve.
    pub(crate) pooled: Option<u32>,
    /// When it started, for a task of a band of service (its step budget).
    pub(crate) started: Option<Nanos>,
    pub(crate) node_rank: NodeRank,
    pub(crate) version: u64,
    /// The node of a graph the task runs for (lot L3).
    pub(crate) node: Option<crate::graph::NodeOfTask<'t>>,
    /// The place of the job in steps whose step runs (lot L4).
    pub(crate) job: Option<u32>,
}

impl<'t> TaskContext<'t> {
    /// The arena of the participant, lent for the time the task runs (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.1,
    /// level (a)): what is allocated there cannot outlive the task.
    #[inline]
    pub fn scratch(&self) -> &TaskScratch<'t> {
        self.scratch
    }

    /// The participant that runs the task.
    #[inline]
    pub fn participant(&self) -> ParticipantIndex {
        ParticipantIndex(self.participant)
    }

    /// The band the task runs in.
    #[inline]
    pub fn band(&self) -> Band {
        self.band
    }

    /// The rank of the node, for a node of a graph.
    #[inline]
    pub fn node_rank(&self) -> NodeRank {
        self.node_rank
    }

    /// The version of the step: its base plus the rank of the node (§3.7).
    #[inline]
    pub fn version(&self) -> u64 {
        self.version
    }

    /// What the slot of the graph the task runs for says of its systems suspended after a panic,
    /// as its step sees them, read before `is_suspended`: a change that crosses the two is found by
    /// the next reading, and by `Scheduler::suspensions_moved`; so is a resume asked since the step
    /// began, which only the next one obeys. None outside a graph. Four atomic loads.
    #[inline]
    pub fn suspensions(&self) -> Option<SuspensionMark> {
        self.node.map(|of| {
            let now = of.state.suspension_mark(of.slot);
            now.before(of.body.resumes_past(&of.state.run.resumes))
        })
    }

    /// Whether the node `node` of the graph the task runs for is suspended after a panic in its
    /// step: a resume asked since the step began is one of the next. Three atomic loads at most.
    pub fn is_suspended(&self, node: NodeRank) -> bool {
        self.node
            .is_some_and(|of| of.body.is_suspended_in(node.0, &of.state.run.resumes))
    }

    /// Whether the task was cancelled by its handle: one relaxed read; a task reads it
    /// between two steps of its work.
    #[inline]
    pub fn is_cancelled(&self) -> bool {
        self.pooled
            .is_some_and(|slot| self.shared.pool.is_cancelled(slot))
            || self
                .node
                .is_some_and(|node| crate::graph::run_failed(self.shared, node.slot))
            || self
                .job
                .is_some_and(|place| self.shared.jobs.is_cancelled(place))
    }

    /// Publishes the progress of the job in steps this task is a step of (§3.13): a ratio from
    /// 0 to 1 and the name of its stage, read by `JobSpawner::job_state`. Outside a job, it
    /// does nothing. A relaxed write and the stage written; a reader holds it for one copy.
    #[inline]
    pub fn publish_progress(&self, ratio: f32, stage: &'static str) {
        if let Some(place) = self.job {
            self.shared.jobs.publish_progress(place, ratio, stage);
        }
    }

    /// Arms a timer from a task, as `Scheduler::arm_timer` does. The task of a timer that
    /// arms again from the keeper of time wakes nobody.
    ///
    /// # Errors
    ///
    /// `task.timer_table_full`, `task.timer_period_invalid`, `task.stopping`.
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError> {
        crate::timer::arm_timer(self.shared, spec, Some(self.participant))
    }

    /// Disarms a timer from a task, as `Scheduler::disarm_timer` does: whether it was armed.
    pub fn disarm_timer(&self, timer: TimerHandle) -> bool {
        crate::timer::disarm_timer(self.shared, timer, Some(self.participant))
    }

    /// Changes the period of a timer from a task, as `Scheduler::retime_timer` does: whether it
    /// is armed; refused once the stop is written.
    pub fn retime_timer(&self, timer: TimerHandle, period: NanoDuration) -> bool {
        crate::timer::retime_timer(self.shared, timer, period, Some(self.participant))
    }

    /// Sets the deadline of `wake_service_at` from a task, as the scheduler's does.
    pub fn wake_service_at(&self, at: Nanos, kind: &'static TaskKind, payload: TaskPayload) {
        crate::timer::set_service_deadline(self.shared, at, kind, payload, Some(self.participant));
    }

    /// Posts a child of the node this task runs for (§3.7, nesting): counted in the node,
    /// which ends only after it. Outside a node of a graph, a task of fixed payload in the
    /// band of this task.
    ///
    /// # Errors
    ///
    /// `task.pool_full`, `task.queue_full`.
    pub fn spawn_child(
        &self,
        kind: &'static TaskKind,
        payload: TaskPayload,
    ) -> Result<(), TaskError> {
        crate::graph::spawn_child(self, kind, payload)
    }

    /// Whether the task should give the hand back: the budget of its step spent (a task of
    /// a band of service; the budget is `task.background_step_budget_fraction` of the
    /// period of the image), or a higher band has work. One read of the clock, and the reads
    /// of `frame_queued`: the masks, then, unless a run is open with a bit posed, the global
    /// shelves; the queues behind a bit only between two runs.
    #[inline]
    pub fn should_yield(&self) -> bool {
        if !self.band.is_frame() && self.shared.frame_queued() {
            return true;
        }
        // A budget of zero: the period of the image is unknown, and no step is cut.
        self.started.is_some_and(|started| {
            let budget = NanoDuration(self.shared.tunables.step_budget_ns.load(Ordering::Relaxed));
            budget.0 > 0 && self.shared.clock.now().saturating_since(started) > budget
        })
    }

    /// Whether a run of a frame band is open now: what a task of the band `Frame` posted between two
    /// runs reads to give way to the image, where `should_yield` looks only at the background. One
    /// atomic read.
    #[inline]
    pub fn frame_run_open(&self) -> bool {
        self.shared.runs_open.load(Ordering::Acquire) > 0
    }

    /// Whether a piece of work too long for one step is left to the workers of service
    /// (`JobTraits::indivisible`): a frame worker runs this one, and the scheduler has workers of
    /// service. Anyone else plays it here: a job that waited for it on the shelf such a worker
    /// empties first would hold back the very step it waits for.
    pub fn leaves_long_steps(&self) -> bool {
        self.shared.slots[self.participant].occupant() == Occupant::FrameWorker
            && self.shared.family_size(Family::Service) > 0
    }

    /// Posts a task of fixed payload as this participant (§3.6): a task of a frame band goes
    /// to its own queue, then to the global one, and runs here at once when both are full;
    /// a task of a band of service goes to the global shelf of its band.
    ///
    /// # Errors
    ///
    /// `task.pool_full`; `task.queue_full` for a task of a band of service whose global
    /// shelf is full.
    pub fn spawn_fixed(
        &self,
        kind: &'static TaskKind,
        payload: TaskPayload,
        band: Band,
    ) -> Result<(), TaskError> {
        let placed = post(
            self.shared,
            PooledTask::Fixed { kind, payload },
            band,
            TaskTraits::default(),
            Poster::Participant(self.participant),
        )?;
        if let Placed::RunNow(posted) = placed {
            // Run here, marked as the task in flight, then the task that posted it again.
            run_inline(
                self.shared,
                self.participant,
                band,
                self.scratch,
                posted.slot,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicU64, Ordering};

    use t3dd_base::NanoDuration;

    use super::TaskContext;
    use crate::commands::TaskSettings;
    use crate::fixed::{TaskKind, TaskPayload};
    use crate::participant::{AttachedRole, Count, SchedulerConfig, TaskError};
    use crate::queue::Band;
    use crate::test_support::threadless_on;
    use crate::threads::CoreOccupancy;
    use t3dd_topology::test_support::one_level_machine;

    /// The fewest places of a global queue and of the queue of a participant the settings
    /// admit, so that they fill soon.
    const GLOBAL: u32 = *TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start();
    const LOCAL: u32 = *TaskSettings::LOCAL_QUEUE_SLOTS_RANGE.start();

    /// Runs that did not see themselves marked as running, and runs.
    static UNMARKED: AtomicU64 = AtomicU64::new(0);
    static RUNS: AtomicU64 = AtomicU64::new(0);

    /// Whether the participant running `ctx` is marked as running a task of its band.
    fn marked(ctx: &TaskContext<'_>) -> bool {
        let running = ctx.shared.slots[ctx.participant]
            .state
            .running
            .load(Ordering::Acquire);
        usize::from(running) == ctx.band.rank() + 1
    }

    fn note_running(ctx: &TaskContext<'_>, _: TaskPayload) {
        if !marked(ctx) || !ctx.shared.frame_in_flight() {
            UNMARKED.fetch_add(1, Ordering::AcqRel);
        }
        RUNS.fetch_add(1, Ordering::AcqRel);
    }

    static NOTE_RUNNING: TaskKind = TaskKind {
        name: "test.note_running",
        run: note_running,
    };

    /// Posts, from inside a task of a frame, tasks of the band `Urgent` that find every
    /// queue full: each runs on the spot, then the outer task is marked again.
    fn post_inline(ctx: &TaskContext<'_>, _: TaskPayload) {
        for _ in 0..3 {
            if ctx
                .spawn_fixed(&NOTE_RUNNING, TaskPayload::default(), Band::Urgent)
                .is_err()
            {
                UNMARKED.fetch_add(1, Ordering::AcqRel);
            }
        }
        if !marked(ctx) {
            UNMARKED.fetch_add(1, Ordering::AcqRel);
        }
    }

    static POST_INLINE: TaskKind = TaskKind {
        name: "test.post_inline",
        run: post_inline,
    };

    /// Fills, from inside a task, its own queue of each band of a frame — what an attached
    /// thread posts outside a task goes on the global shelf — then
    /// posts one more task, which finds every queue full and runs on the spot.
    fn fill_own(ctx: &TaskContext<'_>, _: TaskPayload) {
        for band in [Band::Urgent, Band::Frame] {
            for _ in 0..LOCAL {
                if ctx
                    .spawn_fixed(&NOTE_RUNNING, TaskPayload::default(), band)
                    .is_err()
                {
                    UNMARKED.fetch_add(1, Ordering::AcqRel);
                }
            }
        }
        if ctx
            .spawn_fixed(&NOTE_RUNNING, TaskPayload::default(), Band::Frame)
            .is_err()
        {
            UNMARKED.fetch_add(1, Ordering::AcqRel);
        }
        if !marked(ctx) {
            UNMARKED.fetch_add(1, Ordering::AcqRel);
        }
    }

    static FILL_OWN: TaskKind = TaskKind {
        name: "test.fill_own",
        run: fill_own,
    };

    /// A task run on the spot because every queue is full is marked as running, as any
    /// other: the probe sees work in flight, and never runs during it.
    #[test]
    fn a_task_run_on_the_spot_is_in_flight() -> Result<(), TaskError> {
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.global_queue_slots = Count::Set(GLOBAL);
        config.local_queue_slots = LOCAL;
        let scheduler = threadless_on(&config, &one_level_machine(2));
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let place = me.id().map_or(usize::MAX, |id| id.place);
        // The global queue of each band of a frame filled: what the thread posts outside a
        // task goes there.
        for band in [Band::Urgent, Band::Frame] {
            for _ in 0..GLOBAL {
                me.spawn_fixed(&NOTE_RUNNING, TaskPayload::default(), band)?;
            }
        }
        assert_eq!(RUNS.load(Ordering::Acquire), 0);
        // The global queue full: run here, at once, marked; from inside it, `LOCAL` in its own
        // queue of each band filled, then every queue full: run on the spot, marked.
        me.spawn_fixed(&FILL_OWN, TaskPayload::default(), Band::Frame)?;
        assert_eq!(RUNS.load(Ordering::Acquire), 1);
        // From inside a task run on the spot, the same, and the outer task marked again.
        me.spawn_fixed(&POST_INLINE, TaskPayload::default(), Band::Frame)?;
        assert_eq!(RUNS.load(Ordering::Acquire), 4);
        assert_eq!(
            scheduler.shared.slots[place]
                .state
                .running
                .load(Ordering::Acquire),
            0
        );
        assert!(
            me.pump(NanoDuration(u64::MAX))
                .is_ok_and(|report| report.idle)
        );
        // Each global and each own queue of the two bands, and the four run on the spot.
        assert_eq!(
            RUNS.load(Ordering::Acquire),
            u64::from(2 * (GLOBAL + LOCAL) + 4)
        );
        assert_eq!(UNMARKED.load(Ordering::Acquire), 0);
        Ok(())
    }
}
