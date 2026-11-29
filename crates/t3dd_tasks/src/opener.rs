//! What opens, off the frame, what a background work keeps beyond its own end: lanes,
//! dedicated threads, tasks of fixed payload and timers. A clonable handle on the shared state
//! of the scheduler, given only to whom the owner of the scheduler hands it — never to a node of
//! a step, where opening a lane would allocate.
//!
//! Each opening calls the very function `Scheduler` calls, so it refuses with the same errors.
//! Its cost: one clone of a reference count when it is handed out; nothing else.

use std::sync::Arc;

use crate::fixed::{PooledTask, TaskKind, TaskPayload, TaskTraits};
use crate::lane::{Lane, LaneSpec};
use crate::participant::{Poster, Shared, TaskError, post};
use crate::queue::Band;
use crate::threads::{DedicatedContext, DedicatedSpec, DedicatedThread};
use crate::timer::{TimerHandle, TimerSpec};

/// Opens, off the frame, what a background work keeps (`Scheduler::task_opener`): it holds the
/// shared state of the scheduler, never the scheduler itself, so it never keeps the workers
/// going; once the scheduler stops, every opening is refused with `task.stopping`.
#[derive(Clone)]
pub struct TaskOpener {
    shared: Arc<Shared>,
}

impl TaskOpener {
    /// The opener over `shared`.
    pub(crate) fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }

    /// Opens a lane, as `Scheduler::open_lane`: it allocates the queue of the lane.
    ///
    /// # Errors
    ///
    /// `task.lane_table_full`, `task.stopping`.
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError> {
        crate::lane::open_lane(&self.shared, spec)
    }

    /// Starts a dedicated thread through the provider, as `Scheduler::spawn_dedicated`.
    ///
    /// # Errors
    ///
    /// `task.too_many_threads` past `task.max_dedicated_threads`; `task.thread_spawn_failed`.
    pub fn spawn_dedicated(
        &self,
        spec: DedicatedSpec,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>,
    ) -> Result<DedicatedThread, TaskError> {
        crate::threads::spawn_dedicated(&self.shared, spec, body)
    }

    /// Posts a task of fixed payload from a thread that does not participate, as
    /// `Scheduler::spawn_fixed`: on the global shelf of its band, refused when full.
    ///
    /// # Errors
    ///
    /// `task.pool_full`, `task.queue_full`, `task.stopping`.
    pub fn spawn_fixed(
        &self,
        kind: &'static TaskKind,
        payload: TaskPayload,
        band: Band,
    ) -> Result<(), TaskError> {
        post(
            &self.shared,
            PooledTask::Fixed { kind, payload },
            band,
            TaskTraits::default(),
            Poster::Outside,
        )
        .map(drop)
    }

    /// Arms a timer, as `Scheduler::arm_timer`.
    ///
    /// # Errors
    ///
    /// `task.timer_table_full`, `task.timer_period_invalid`, `task.stopping`.
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError> {
        crate::timer::arm_timer(&self.shared, spec, None)
    }

    /// Disarms a timer, as `Scheduler::disarm_timer`: after the return no departure begins; one
    /// that runs ends. Whether it was armed.
    pub fn disarm_timer(&self, timer: TimerHandle) -> bool {
        crate::timer::disarm_timer(&self.shared, timer, None)
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;
    use core::sync::atomic::{AtomicBool, Ordering};
    use core::time::Duration;
    use std::sync::mpsc;
    use std::time::Instant;

    use t3dd_base::{ModuleName, NanoDuration, Nanos};
    use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

    use crate::{
        Band, CoreOccupancy, Count, DedicatedRole, DedicatedSpec, LaneSpec, Scheduler,
        SchedulerConfig, TaskContext, TaskError, TaskKind, TaskPayload, ThreadKind, TimerSpec,
    };

    /// The bound of a wait for something that must come: past it, the test fails instead of
    /// hanging. Only a hang reaches it; a slow machine does not change the result.
    const WAIT_LIMIT: Duration = Duration::from_secs(60);

    /// Waits until `done`, at most `WAIT_LIMIT`: whether it came.
    fn until(mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while !done() {
            if start.elapsed() > WAIT_LIMIT {
                return false;
            }
            std::thread::yield_now();
        }
        true
    }

    /// Whether the fixed task the opener posted ran.
    static FIXED_RAN: AtomicBool = AtomicBool::new(false);

    fn mark_fixed(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
        FIXED_RAN.store(true, Ordering::Release);
    }

    static MARK_FIXED: TaskKind = TaskKind {
        name: "test.opener.fixed",
        run: mark_fixed,
    };

    /// Whether the element the lane of the opener received ran.
    static LANE_RAN: AtomicBool = AtomicBool::new(false);

    fn mark_lane(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
        LANE_RAN.store(true, Ordering::Release);
    }

    static MARK_LANE: TaskKind = TaskKind {
        name: "test.opener.lane",
        run: mark_lane,
    };

    fn never(_ctx: &TaskContext<'_>, _payload: TaskPayload) {}

    static NEVER: TaskKind = TaskKind {
        name: "test.opener.timer",
        run: never,
    };

    /// How far after the test a timer of the test is due: an hour, in nanoseconds.
    const FAR_AHEAD_NS: u64 = 3_600_000_000_000;

    /// A timer of `period` (`None`: one due), due far after the test.
    fn timer(name: &'static str, now: Nanos, period: Option<NanoDuration>) -> TimerSpec {
        TimerSpec {
            name,
            module: ModuleName("test"),
            kind: &NEVER,
            payload: TaskPayload([0; 4]),
            first_due: Nanos(now.0.saturating_add(FAR_AHEAD_NS)),
            period,
            tolerance_ns: None,
        }
    }

    fn machine() -> CpuTopology {
        let description = TopologyDescription::of_levels(
            vec![LevelDescription::cores("Performance", 4)],
            128,
            16_384,
        );
        match CpuTopology::from_description(&description) {
            Ok(topology) => topology,
            Err(error) => panic!("a test topology: {error}"),
        }
    }

    /// Each opening of the opener lands in the state of the scheduler that gave it — what it
    /// opens, the scheduler lists, and what one arms, the other disarms — refuses as the
    /// scheduler refuses, and is refused once the scheduler stopped.
    #[test]
    fn task_opener_opens_like_the_scheduler() -> Result<(), TaskError> {
        let mut config = SchedulerConfig::default();
        config.throttle.probe = false;
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        let scheduler = Scheduler::start(&config, &machine())?;
        let opener = scheduler.task_opener().clone();

        let lane = opener.open_lane(LaneSpec {
            name: "test.opener.lane",
            max_concurrent: NonZeroU32::MIN,
            capacity: NonZeroU32::MIN,
            band: Band::Deferred,
        })?;
        let lanes = scheduler.lane_list();
        assert!(lanes.iter().any(|lane| lane.name == "test.opener.lane"));
        lane.push(&MARK_LANE, TaskPayload([0; 4]), None)?;
        assert!(until(|| LANE_RAN.load(Ordering::Acquire)));

        opener.spawn_fixed(&MARK_FIXED, TaskPayload([0; 4]), Band::Deferred)?;
        assert!(until(|| FIXED_RAN.load(Ordering::Acquire)));

        let (release, released) = mpsc::channel::<()>();
        let thread = opener.spawn_dedicated(
            DedicatedSpec {
                name: "test-opener-dedicated",
                role: DedicatedRole::Service,
                class: None,
                stack_bytes: None,
                occupancy: CoreOccupancy::Sleeping,
            },
            Box::new(move |_context| {
                let _ = released.recv();
            }),
        )?;
        assert!(scheduler.thread_list().iter().any(|record| {
            record.name == "test-opener-dedicated"
                && record.kind == ThreadKind::Dedicated(DedicatedRole::Service)
        }));
        drop(release);
        assert!(until(|| thread.is_finished()));

        let now = scheduler.clock().now();
        let armed = opener.arm_timer(timer("test.opener.armed", now, None))?;
        assert!(
            scheduler
                .timer_list()
                .iter()
                .any(|reading| reading.name == "test.opener.armed")
        );
        assert!(scheduler.disarm_timer(armed), "the scheduler disarms it");
        assert!(!opener.disarm_timer(armed), "already disarmed");
        let other = scheduler.arm_timer(timer("test.opener.other", now, None))?;
        assert!(opener.disarm_timer(other), "the opener disarms it");

        let zero = Some(NanoDuration(0));
        let by_scheduler = scheduler.arm_timer(timer("test.opener.zero", now, zero));
        let by_opener = opener.arm_timer(timer("test.opener.zero", now, zero));
        assert!(matches!(by_scheduler, Err(TaskError::TimerPeriodInvalid)));
        assert!(matches!(by_opener, Err(TaskError::TimerPeriodInvalid)));

        let _ = scheduler.stop();
        let lane_after = opener.open_lane(LaneSpec {
            name: "test.opener.late",
            max_concurrent: NonZeroU32::MIN,
            capacity: NonZeroU32::MIN,
            band: Band::Deferred,
        });
        assert!(matches!(lane_after, Err(TaskError::Stopping)));
        let timer_after = opener.arm_timer(timer("test.opener.late", now, None));
        assert!(matches!(timer_after, Err(TaskError::Stopping)));
        let fixed_after = opener.spawn_fixed(&MARK_FIXED, TaskPayload([0; 4]), Band::Deferred);
        assert!(matches!(fixed_after, Err(TaskError::Stopping)));
        Ok(())
    }
}
