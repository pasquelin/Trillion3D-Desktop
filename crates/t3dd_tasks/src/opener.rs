//! What opens, off the frame, what a background work keeps beyond its own end: lanes,
//! dedicated threads, tasks of fixed payload, timers, priming tasks and jobs in steps. A
//! clonable handle on the shared state of the scheduler, given only to whom the owner of the
//! scheduler hands it — never to a node of a step, where opening a lane would allocate.
//!
//! Each opening calls the very function `Scheduler` calls, so it refuses with the same errors.
//! A thread or a timer may be opened for a module: the tables of the scheduler then note the
//! module, and `close_owned` closes, after the stop of that module, what it still holds.
//! It holds the shared state of the scheduler weakly: a work of the background that keeps it —
//! a preparation still queued in the scheduler's own tables — never keeps the scheduler alive,
//! and once the scheduler is gone — or its stop written — every opening is refused with
//! `task.stopping`. Once the stop is written, by the very functions `Scheduler` and
//! `JobSpawner` call: a job reads `Running` while a step of it is under way, otherwise its end
//! when one is written for it, `Finished` when none is; a cancel answers false, though a step
//! under way still reads it; a change of the period of a timer is refused. A disarm, the close
//! of what a module holds and the count of its threads still act after it, as the threads of a
//! module and a round of timers already begun outlive the stop.
//! Its cost: one clone of a weak count when it is handed out; at each opening, one upgrade of
//! that count, off the frame.

use std::sync::{Arc, Weak};

use t3dd_base::{ModuleName, NanoDuration};
use t3dd_topology::ThreadClass;

use crate::fixed::{TaskKind, TaskPayload};
use crate::job::{JobHandle, JobTraits, SteppedJob, SteppedJobState};
use crate::lane::{Lane, LaneSpec};
use crate::participant::{AttachedThread, Shared, TaskError, attach_main, post_fixed_outside};
use crate::priming::{Priming, PrimingSpec};
use crate::queue::Band;
use crate::threads::{
    CoreOccupancy, DedicatedContext, DedicatedSpec, DedicatedThread, TaskOwner, ThreadWatch,
};
use crate::timer::{TimerHandle, TimerSpec};

/// What `TaskOpener::close_owned` did for a life of a module: the timers it disarmed, the
/// threads it asked to stop because nobody had, and a watch of every thread of the life still
/// running, asked by its module or by the close. The caller waits on these watches, never on
/// the threads: a thread is reported only if it still runs past the time its module gives its
/// threads to end, so a thread that ends by itself soon after — its channel closed by the
/// stop — is never reported.
#[derive(Debug, Default)]
pub struct OwnedReport {
    /// The timers of the module still armed, disarmed.
    pub timers_disarmed: u32,
    /// The threads of the life still running that nobody had asked to stop, asked now.
    pub threads_asked: u32,
    /// A watch of every thread of the life still running. The caller's vector, which the close
    /// adds to: reserved by the caller for every thread a life may hold, the close allocates
    /// nothing.
    pub still_running: Vec<ThreadWatch>,
}

/// Opens, off the frame, what a background work keeps (`Scheduler::task_opener`): it holds the
/// shared state of the scheduler weakly, so it keeps neither the workers going nor the state
/// alive; once the scheduler stops, every opening is refused with `task.stopping`.
#[derive(Clone)]
pub struct TaskOpener {
    shared: Weak<Shared>,
}

impl core::fmt::Debug for TaskOpener {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TaskOpener")
            .field("scheduler_alive", &(self.shared.strong_count() > 0))
            .finish()
    }
}

impl TaskOpener {
    /// The opener over `shared`.
    pub(crate) fn new(shared: &Arc<Shared>) -> Self {
        Self {
            shared: Arc::downgrade(shared),
        }
    }

    /// The shared state, while the scheduler lives.
    fn shared(&self) -> Result<Arc<Shared>, TaskError> {
        self.shared.upgrade().ok_or(TaskError::Stopping)
    }

    /// Starts `job`, a job in steps of the engine, as `JobSpawner::spawn_job` — the same
    /// function: the same errors, the same sense (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2). The
    /// way `ModuleOpener` posts a work of the background in the name of a module.
    ///
    /// # Errors
    ///
    /// `task.job_table_full`, `task.blocking_without_worker`, `task.stopping` — the scheduler
    /// gone included.
    pub fn spawn_job(
        &self,
        job: Box<dyn SteppedJob>,
        traits: JobTraits,
    ) -> Result<JobHandle, TaskError> {
        crate::job::spawn_stepped(&*self.shared()?, job, traits)
    }

    /// Cancels the job of `handle`, as `JobSpawner::cancel_job` — the same function: whether it
    /// was still there; false once the stop of the scheduler is written, or the scheduler gone.
    pub fn cancel_job(&self, handle: JobHandle) -> bool {
        self.shared
            .upgrade()
            .is_some_and(|shared| crate::job::cancel_stepped(&shared, handle))
    }

    /// What the job of `handle` is now, as `JobSpawner::job_state` — the same function: once the
    /// stop of the scheduler is written, `Running` while a step of it is under way, otherwise its
    /// end if one is written for it, `Finished` when none is; `Finished` once the scheduler is
    /// gone.
    pub fn job_state(&self, handle: JobHandle) -> SteppedJobState {
        self.shared
            .upgrade()
            .map_or(SteppedJobState::Finished, |shared| {
                crate::job::stepped_state(&shared, handle)
            })
    }

    /// Opens a lane, as `Scheduler::open_lane`: it allocates the queue of the lane.
    ///
    /// # Errors
    ///
    /// `task.lane_table_full`, `task.lane_too_large`, `task.stopping`.
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError> {
        crate::lane::open_lane(&self.shared()?, spec)
    }

    /// Starts a dedicated thread through the provider, as `Scheduler::spawn_dedicated`.
    ///
    /// # Errors
    ///
    /// `task.too_many_threads` past `task.max_dedicated_threads`; `task.thread_spawn_failed`;
    /// `task.stopping`.
    pub fn spawn_dedicated(
        &self,
        spec: DedicatedSpec,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>,
    ) -> Result<DedicatedThread, TaskError> {
        crate::threads::spawn_dedicated(&self.shared()?, spec, body)
    }

    /// Attaches the calling thread, the main thread of the process, in the role `Main` at the
    /// class `class`, posed and read back, as `Scheduler::attach_current_thread` does for the
    /// other roles: the loop of the system's events of the module `window` attaches itself, on
    /// the main thread the facade gave it (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.6, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). The attached
    /// thread runs only the tasks bound to it, and never steals.
    ///
    /// # Errors
    ///
    /// As `Scheduler::attach_current_thread`: `task.too_many_threads` past
    /// `task.attached_participants_max`, `task.stopping`; a task or a worker is never attached.
    pub fn attach_main(
        &self,
        class: ThreadClass,
        occupancy: CoreOccupancy,
    ) -> Result<AttachedThread, TaskError> {
        attach_main(&self.shared()?, class, occupancy)
    }

    /// Starts a dedicated thread for the life `owner` of a module, as `spawn_dedicated`: the
    /// list of the threads notes the module and its life, which `close_owned` and
    /// `threads_alive` read.
    ///
    /// # Errors
    ///
    /// `task.too_many_threads` past `task.max_dedicated_threads`; `task.thread_spawn_failed`;
    /// `task.stopping`.
    pub fn spawn_dedicated_for(
        &self,
        owner: TaskOwner,
        spec: DedicatedSpec,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>,
    ) -> Result<DedicatedThread, TaskError> {
        crate::threads::spawn_dedicated_for(&self.shared()?, Some(owner), None, spec, body)
    }

    /// Starts one of several dedicated threads of the same spec — one per window, per output
    /// or per device — for the life `owner` of a module, as `spawn_dedicated_for`: the list
    /// shows it as `<name>-<index>`, and its body reads its index (`DedicatedContext::index`).
    ///
    /// # Errors
    ///
    /// As `spawn_dedicated_for`.
    pub fn spawn_dedicated_indexed_for(
        &self,
        owner: TaskOwner,
        spec: DedicatedSpec,
        index: u32,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>,
    ) -> Result<DedicatedThread, TaskError> {
        crate::threads::spawn_dedicated_for(&self.shared()?, Some(owner), Some(index), spec, body)
    }

    /// The threads of the module `module` still running that a life before `before_instance`
    /// opened: what a switch-on reads before it opens again what the life before held. Off the
    /// frame: one walk of the list of the threads, under its lock; 0 once the shared state is
    /// gone.
    pub fn threads_alive(&self, module: ModuleName, before_instance: u32) -> u32 {
        // The upgrade alone, not the stop: the stop of the scheduler neither asks nor waits for
        // a dedicated thread, which runs on after it; a 0 read while one still runs would be
        // false.
        self.shared.upgrade().map_or(0, |shared| {
            shared.threads.alive_before(module, before_instance)
        })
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
        post_fixed_outside(&*self.shared()?, kind, payload, band)
    }

    /// Arms a timer, as `Scheduler::arm_timer`.
    ///
    /// # Errors
    ///
    /// `task.timer_table_full`, `task.timer_period_invalid`, `task.stopping`.
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError> {
        crate::timer::arm_timer(&*self.shared()?, spec, None)
    }

    /// Disarms a timer, as `Scheduler::disarm_timer`: after the return no departure begins; one
    /// that runs ends. Whether it was armed; false once the scheduler is gone.
    pub fn disarm_timer(&self, timer: TimerHandle) -> bool {
        // The upgrade alone, not the stop: a round of the timers begun before the stop is not
        // cut by it, so a timer left armed could still depart after a disarm that refused; the
        // table outlives the stop, and a disarm there is safe.
        self.shared
            .upgrade()
            .is_some_and(|shared| crate::timer::disarm_timer(&shared, timer, None))
    }

    /// Changes the period of a timer, from its next due on, as `Scheduler::retime_timer`.
    /// Whether it is armed; a period of zero is refused; false once the stop of the scheduler is
    /// written — the same function — or the scheduler gone.
    pub fn retime_timer(&self, timer: TimerHandle, period: NanoDuration) -> bool {
        self.shared
            .upgrade()
            .is_some_and(|shared| crate::timer::retime_timer(&shared, timer, period, None))
    }

    /// Enlists a priming task, as `Scheduler::enlist_priming`: what the preparation of a module
    /// calls, its module filled in by its context. It waits for no thread to play it.
    ///
    /// # Errors
    ///
    /// `task.priming_table_full` when every case of `task.priming.max_entries` is taken, or
    /// that setting is 0; `task.stopping`.
    pub fn enlist_priming(&self, spec: PrimingSpec) -> Result<Priming, TaskError> {
        crate::priming::enlist(&self.shared()?, spec)
    }

    /// Closes what the life `owner` of a module still holds, after its stop: every timer of the
    /// module still armed is disarmed (those of a life before were disarmed at its own stop);
    /// every thread this life opened still running and never asked to stop is asked; a watch of
    /// every thread of this life still running, asked before or now, goes to `report`, which
    /// this call adds to. The threads of a life before are neither asked nor watched again. It
    /// never waits for a thread. Off the frame: one walk of the timers (atomic reads) and one of
    /// the threads, under the lock of their list; no allocation while `report.still_running`
    /// has room.
    pub fn close_owned(&self, owner: TaskOwner, report: &mut OwnedReport) {
        // The upgrade alone, not the stop: a life may end after the stop of the scheduler —
        // a host stopped after the scheduler —, and its threads, which the stop neither asks
        // nor waits for, are asked and watched as before it; nothing else ends them.
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        // Its timers too, as `disarm_timer`: a round begun before the stop is not cut by it.
        report.timers_disarmed = report
            .timers_disarmed
            .saturating_add(crate::timer::close_owned_timers(&shared, owner.module));
        crate::threads::close_owned_threads(
            &shared,
            owner,
            &mut report.threads_asked,
            &mut report.still_running,
        );
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;
    use core::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use t3dd_topology::CpuTopology;
    use t3dd_topology::test_support::TEST_CORES;

    use t3dd_base::{ModuleName, NanoDuration, Nanos};

    use crate::participant::until;
    use crate::threads::priming_tests::{PLAY_NOTHING, module_of};
    use crate::{
        Band, DedicatedRole, DedicatedSpec, LaneSpec, Scheduler, SchedulerConfig, TaskContext,
        TaskError, TaskKind, TaskPayload, ThreadKind, TimerSpec,
    };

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
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &NEVER,
            payload: TaskPayload([0; 4]),
            first_due: now.saturating_add(NanoDuration(FAR_AHEAD_NS)),
            period,
            tolerance_ns: None,
        }
    }

    /// Each opening of the opener lands in the state of the scheduler that gave it — what it
    /// opens, the scheduler lists, and what one arms, the other disarms — refuses as the
    /// scheduler refuses, and is refused once the scheduler stopped.
    #[test]
    fn task_opener_opens_like_the_scheduler() -> Result<(), TaskError> {
        let config = SchedulerConfig::for_tests(1, 1);
        let scheduler = Scheduler::start(&config, &CpuTopology::given_one_level(TEST_CORES)?)?;
        let opener = scheduler.task_opener();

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
            DedicatedSpec::sleeping_service("test-opener-dedicated"),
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
        let owner = crate::TaskOwner {
            module: t3dd_base::test_support::TEST_MODULE,
            instance: 1,
        };
        // The handles above, of the lane and of the thread, still hold the shared state: only
        // the stop refuses.
        assert!(
            opener.shared().is_ok(),
            "the shared state is gone: the refusal would not be the stop's"
        );
        let thread_after = opener.spawn_dedicated_for(
            owner,
            DedicatedSpec::sleeping_service("test-opener-late"),
            Box::new(|_context| {}),
        );
        assert!(matches!(thread_after, Err(TaskError::Stopping)));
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
        let mut report = crate::OwnedReport::default();
        opener.close_owned(owner, &mut report);
        assert_eq!((report.timers_disarmed, report.threads_asked), (0, 0));
        Ok(())
    }

    /// What the opener enlists lands in the table of the scheduler that gave it, under the
    /// module of its spec, and leaves it when dropped; once the scheduler stopped, it refuses.
    #[test]
    fn task_opener_enlists_like_the_scheduler() -> Result<(), TaskError> {
        let config = SchedulerConfig::for_tests(1, 1);
        let scheduler = Scheduler::start(&config, &CpuTopology::given_one_level(TEST_CORES)?)?;
        let opener = scheduler.task_opener();
        let spec = crate::PrimingSpec {
            kind: &PLAY_NOTHING,
            payload: TaskPayload([0; 4]),
            module: ModuleName("test.opener"),
        };
        let priming = opener.enlist_priming(spec)?;
        assert_eq!(
            module_of(&scheduler, PLAY_NOTHING.name).as_deref(),
            Some("test.opener"),
            "the enlistment is not in the table under its module"
        );
        drop(priming);
        assert_eq!(
            module_of(&scheduler, PLAY_NOTHING.name),
            None,
            "a dropped enlistment stays in the table"
        );
        let _ = scheduler.stop();
        assert!(matches!(
            opener.enlist_priming(spec),
            Err(TaskError::Stopping)
        ));
        Ok(())
    }
}
