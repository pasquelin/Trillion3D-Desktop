//! The errors of the core of the scheduler, each with its stable code of the domain `task`
//! (§4, a closed list; lot L5 lists the whole domain). Small and `Copy`: an error never
//! allocates.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_topology::TopologyError;

/// The codes the core of the scheduler gives; t3dd_topology declares
/// `task.topology_invalid` and `task.class_refused`.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// The reserve of tasks of fixed payload is full: the poster keeps the task.
        pub POOL_FULL = "task.pool_full"
    );
    t3dd_base::error_code!(
        /// The inbox of an attached thread is full: the poster keeps the task.
        pub INBOX_FULL = "task.inbox_full"
    );
    t3dd_base::error_code!(
        /// The global queue of the band is full: refused to the poster, never run on the
        /// spot by a thread that does not serve the band.
        pub QUEUE_FULL = "task.queue_full"
    );
    t3dd_base::error_code!(
        /// A blocking task posted in a band of a frame.
        pub BLOCKING_IN_FRAME_BAND = "task.blocking_in_frame_band"
    );
    t3dd_base::error_code!(
        /// A blocking task where no worker of service exists (zero threads).
        pub BLOCKING_WITHOUT_WORKER = "task.blocking_without_worker"
    );
    t3dd_base::error_code!(
        /// The provider of threads could not start one.
        pub THREAD_SPAWN_FAILED = "task.thread_spawn_failed"
    );
    t3dd_base::error_code!(
        /// More threads than the scheduler keeps places for.
        pub TOO_MANY_THREADS = "task.too_many_threads"
    );
    t3dd_base::error_code!(
        /// The scheduler is stopping.
        pub STOPPING = "task.stopping"
    );
    t3dd_base::error_code!(
        /// An opening asked through the handle of a life of a module that ended: nothing of a
        /// life that ended opens, and what crossed its end is closed again.
        pub OWNER_REVOKED = "task.owner_revoked"
    );
    t3dd_base::error_code!(
        /// What was asked does not exist on this platform.
        pub UNSUPPORTED_ON_PLATFORM = "task.unsupported_on_platform"
    );
    t3dd_base::error_code!(
        /// A wait or an attach from inside a task (§3.10): refused at once, never a wait.
        pub WAIT_INSIDE_TASK = "task.wait_inside_task"
    );
    t3dd_base::error_code!(
        /// A wait or an attach on a worker, outside a task (§3.10): refused at once, never a
        /// wait.
        pub WAIT_ON_WORKER = "task.wait_on_worker"
    );
    t3dd_base::error_code!(
        /// Another thread already waits for this task: one waiter per task.
        pub WAIT_TAKEN = "task.wait_taken"
    );
    t3dd_base::error_code!(
        /// The queue of a lane is full (lot L4): the poster keeps its element.
        pub LANE_FULL = "task.lane_full"
    );
    t3dd_base::error_code!(
        /// Every case of the table of the lanes is taken (`task.max_lanes`).
        pub LANE_TABLE_FULL = "task.lane_table_full"
    );
    t3dd_base::error_code!(
        /// A lane asked with a capacity past the most this scheduler admits
        /// (`task.max_lane_capacity`, within the address space of the target): no case taken,
        /// nothing allocated.
        pub LANE_TOO_LARGE = "task.lane_too_large"
    );
    t3dd_base::error_code!(
        /// Every case of the table of the timers is taken (`task.max_timers`).
        pub TIMER_TABLE_FULL = "task.timer_table_full"
    );
    t3dd_base::error_code!(
        /// A timer asked with a period of zero (amendment 24 point 6): a period is at least
        /// one nanosecond; a timer of one due gives none.
        pub TIMER_PERIOD_INVALID = "task.timer_period_invalid"
    );
    t3dd_base::error_code!(
        /// Every place of the reserve of the jobs is taken (`task.job_slots`, or the places of
        /// the jobs of the commands).
        pub JOB_TABLE_FULL = "task.job_table_full"
    );
    t3dd_base::error_code!(
        /// A step of a job in steps panicked: the state of the job carries it
        /// (`SteppedJobState::Failed`); no call gives it as an error.
        pub JOB_PANICKED = "task.job_panicked"
    );
    t3dd_base::error_code!(
        /// The task of the reserve waited for panicked: it ended, its place given back.
        pub TASK_PANICKED = "task.task_panicked"
    );
    t3dd_base::error_code!(
        /// The task of the reserve waited for ended, but whether it panicked is no longer kept:
        /// a later task of its place panicked before the wait read it.
        pub OUTCOME_LOST = "task.outcome_lost"
    );
    t3dd_base::error_code!(
        /// Every case of the table of the priming tasks is taken (`task.priming.max_entries`),
        /// or that setting is 0.
        pub PRIMING_TABLE_FULL = "task.priming_table_full"
    );
    t3dd_base::error_code!(
        /// A priming task gave a fault: the fault it gave goes with it.
        pub PRIMING_FAILED = "task.priming_failed"
    );
    t3dd_base::error_code!(
        /// A priming task panicked.
        pub PRIMING_PANICKED = "task.priming_panicked"
    );

    t3dd_base::error_code!(
        /// A configuration written by hand gives a setting outside the range its declaration
        /// admits, or a combination its declaration refuses: `Scheduler::start` and
        /// `Scheduler::apply` refuse it whole, never bring it back.
        pub SETTING_OUT_OF_RANGE = "task.setting_out_of_range"
    );

    /// Every code this module declares.
    pub static ALL: &[&ErrorCode] = &[
        &POOL_FULL,
        &INBOX_FULL,
        &QUEUE_FULL,
        &BLOCKING_IN_FRAME_BAND,
        &BLOCKING_WITHOUT_WORKER,
        &THREAD_SPAWN_FAILED,
        &TOO_MANY_THREADS,
        &STOPPING,
        &OWNER_REVOKED,
        &UNSUPPORTED_ON_PLATFORM,
        &WAIT_INSIDE_TASK,
        &WAIT_ON_WORKER,
        &WAIT_TAKEN,
        &LANE_FULL,
        &LANE_TABLE_FULL,
        &LANE_TOO_LARGE,
        &TIMER_TABLE_FULL,
        &TIMER_PERIOD_INVALID,
        &JOB_TABLE_FULL,
        &JOB_PANICKED,
        &TASK_PANICKED,
        &OUTCOME_LOST,
        &PRIMING_TABLE_FULL,
        &PRIMING_FAILED,
        &PRIMING_PANICKED,
        &SETTING_OUT_OF_RANGE,
    ];
}

/// What the scheduler refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum TaskError {
    /// `task.pool_full`.
    PoolFull,
    /// `task.inbox_full`.
    InboxFull,
    /// `task.bound_thread_gone`: the attached thread left, its inbox with it (amendment 16
    /// point 7).
    BoundThreadGone,
    /// `task.queue_full`.
    QueueFull,
    /// `task.blocking_in_frame_band`.
    BlockingInFrameBand,
    /// `task.blocking_without_worker`.
    BlockingWithoutWorker,
    /// `task.thread_spawn_failed`, with what the provider said.
    ThreadSpawnFailed {
        /// Why.
        reason: &'static str,
    },
    /// `task.too_many_threads`: which places are all taken.
    TooManyThreads {
        /// The kind of place.
        places: &'static str,
    },
    /// `task.stopping`.
    Stopping,
    /// `task.owner_revoked`: the life of the module that holds the handle has ended.
    OwnerRevoked,
    /// `task.unsupported_on_platform`, with what.
    UnsupportedOnPlatform {
        /// What is missing.
        what: &'static str,
    },
    /// `task.wait_inside_task`: a task asked to wait, or to attach its thread.
    WaitInsideTask,
    /// `task.wait_on_worker`: a worker asked to wait, or to be attached, outside a task.
    WaitOnWorker,
    /// `task.wait_taken`.
    WaitTaken,
    /// `task.task_panicked`: the task waited for panicked.
    TaskPanicked,
    /// `task.outcome_lost`: the task waited for ended; whether it panicked is no longer kept.
    OutcomeLost,
    /// `task.lane_full`.
    LaneFull,
    /// `task.lane_table_full`.
    LaneTableFull,
    /// `task.lane_too_large`: the capacity asked of a lane, and the most admitted here.
    LaneTooLarge {
        /// The elements asked.
        capacity: u32,
        /// The most admitted: `task.max_lane_capacity`, or less where the address space of
        /// the target holds less.
        most: u32,
    },
    /// `task.timer_table_full`.
    TimerTableFull,
    /// `task.timer_period_invalid`.
    TimerPeriodInvalid,
    /// `task.job_table_full`.
    JobTableFull,
    /// `task.priming_table_full`.
    PrimingTableFull,
    /// `task.priming_failed`, with the fault the priming task gave.
    PrimingFailed {
        /// The fault.
        code: ErrorCode,
    },
    /// `task.priming_panicked`.
    PrimingPanicked,
    /// The tags of memory are all taken (`memory.accounts_full`): the arenas of the
    /// participants have none.
    AccountsFull,
    /// An error of the topology (`task.topology_invalid`, `task.class_refused`).
    Topology(TopologyError),
    /// `task.setting_out_of_range`: a setting outside the range its declaration admits.
    SettingOutOfRange {
        /// The setting, by its full name.
        setting: &'static str,
        /// The value given, in the unit of the setting.
        value: SettingNumber,
        /// The lowest value of its range.
        lowest: SettingNumber,
        /// The highest.
        highest: SettingNumber,
    },
    /// `task.setting_out_of_range`: a value of a setting of choice that its declaration does
    /// not offer.
    SettingNotAChoice {
        /// The setting, by its full name.
        setting: &'static str,
        /// The value given, by its name.
        value: &'static str,
    },
    /// `task.setting_out_of_range`: a combination of settings their declaration refuses.
    SettingsRefused {
        /// The settings in cause, by their full names.
        settings: &'static [&'static str],
        /// Why the combination is refused.
        reason: &'static str,
    },
}

/// A number of a setting, as a refusal says it: whole or real. A real is held by its bits,
/// so that a refusal compares as a value does (`Eq`), and a NaN given says itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SettingNumber {
    /// A whole number.
    Whole(u64),
    /// A real, by its bits.
    Real(u64),
}

impl SettingNumber {
    /// The real `value`.
    pub const fn real(value: f64) -> Self {
        Self::Real(value.to_bits())
    }
}

impl fmt::Display for SettingNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Whole(value) => write!(f, "{value}"),
            Self::Real(bits) => write!(f, "{}", f64::from_bits(bits)),
        }
    }
}

impl HasErrorCode for TaskError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::PoolFull => codes::POOL_FULL,
            Self::InboxFull => codes::INBOX_FULL,
            Self::BoundThreadGone => crate::graph::codes::BOUND_THREAD_GONE,
            Self::QueueFull => codes::QUEUE_FULL,
            Self::BlockingInFrameBand => codes::BLOCKING_IN_FRAME_BAND,
            Self::BlockingWithoutWorker => codes::BLOCKING_WITHOUT_WORKER,
            Self::ThreadSpawnFailed { .. } => codes::THREAD_SPAWN_FAILED,
            Self::TooManyThreads { .. } => codes::TOO_MANY_THREADS,
            Self::Stopping => codes::STOPPING,
            Self::OwnerRevoked => codes::OWNER_REVOKED,
            Self::UnsupportedOnPlatform { .. } => codes::UNSUPPORTED_ON_PLATFORM,
            Self::WaitInsideTask => codes::WAIT_INSIDE_TASK,
            Self::WaitOnWorker => codes::WAIT_ON_WORKER,
            Self::WaitTaken => codes::WAIT_TAKEN,
            Self::TaskPanicked => codes::TASK_PANICKED,
            Self::OutcomeLost => codes::OUTCOME_LOST,
            Self::LaneFull => codes::LANE_FULL,
            Self::LaneTableFull => codes::LANE_TABLE_FULL,
            Self::LaneTooLarge { .. } => codes::LANE_TOO_LARGE,
            Self::TimerTableFull => codes::TIMER_TABLE_FULL,
            Self::TimerPeriodInvalid => codes::TIMER_PERIOD_INVALID,
            Self::JobTableFull => codes::JOB_TABLE_FULL,
            Self::PrimingTableFull => codes::PRIMING_TABLE_FULL,
            Self::PrimingFailed { .. } => codes::PRIMING_FAILED,
            Self::PrimingPanicked => codes::PRIMING_PANICKED,
            Self::AccountsFull => t3dd_alloc::codes::ACCOUNTS_FULL,
            Self::Topology(error) => error.code(),
            Self::SettingOutOfRange { .. }
            | Self::SettingNotAChoice { .. }
            | Self::SettingsRefused { .. } => codes::SETTING_OUT_OF_RANGE,
        }
    }
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PoolFull => f.write_str(
                "the reserve of tasks is full (`task.fixed_task_slots`): keep the task and post it again at the next cycle",
            ),
            Self::InboxFull => f.write_str(
                "the inbox of the attached thread is full (`task.attached_inbox_slots`): keep the task and post it again",
            ),
            Self::BoundThreadGone => f.write_str(
                "the attached thread left, its inbox with it: a task bound to it has no one to run it",
            ),
            Self::QueueFull => f.write_str(
                "the global queue of the band is full (`task.global_queue_slots`): keep the task and post it again at the next cycle",
            ),
            Self::BlockingInFrameBand => f.write_str(
                "a blocking task runs only in the bands `service` and `deferred`, never in a band of a frame",
            ),
            Self::BlockingWithoutWorker => f.write_str(
                "a blocking task needs a worker of service, and there is none: where there is no thread, there is no synchronous input or output either",
            ),
            Self::ThreadSpawnFailed { reason } => {
                write!(f, "the provider of threads could not start one: {reason}")
            }
            Self::TooManyThreads { places } => {
                write!(f, "every place for {places} is taken")
            }
            Self::Stopping => f.write_str("the scheduler is stopping"),
            Self::OwnerRevoked => {
                f.write_str("the life of the module that holds this handle has ended")
            }
            Self::UnsupportedOnPlatform { what } => {
                write!(f, "{what} does not exist on this platform")
            }
            Self::WaitInsideTask => f.write_str(
                "a task never waits nor attaches its thread: declare a dependency, a child or a milestone instead",
            ),
            Self::WaitOnWorker => f.write_str(
                "a worker never waits nor is attached: post the work as a task, and let it end",
            ),
            Self::AccountsFull => f.write_str(
                "every tag of memory is taken: the arenas of the participants have none",
            ),
            Self::TaskPanicked => f.write_str("the task waited for panicked"),
            Self::OutcomeLost => f.write_str(
                "the task waited for ended, but whether it panicked is no longer kept: a later task of its place panicked first; keep the outcome in the task itself",
            ),
            Self::WaitTaken => f.write_str(
                "another thread already waits for this task: one waiter per task; ask `is_finished` instead",
            ),
            Self::LaneFull => f.write_str(
                "the queue of the lane is full (its capacity): keep the element and push it again",
            ),
            Self::LaneTableFull => f.write_str(
                "every case of the table of the lanes is taken (`task.max_lanes`): close a lane first",
            ),
            Self::LaneTooLarge { capacity, most } => write!(
                f,
                "a lane of {capacity} elements was asked, past the most admitted here, {most}: ask for fewer; raising `task.max_lane_capacity` helps only while it is that bound, for the address space of the target may bound lower",
            ),
            Self::TimerTableFull => f.write_str(
                "every case of the table of the timers is taken (`task.max_timers`): disarm a timer first",
            ),
            Self::TimerPeriodInvalid => f.write_str(
                "a timer was asked with a period of zero: give a period of one nanosecond at least, or none for a timer of one due",
            ),
            Self::JobTableFull => f.write_str(
                "every place of the reserve of the jobs is taken (`task.job_slots`, or `job.max_running` for the jobs of the commands): start it again once one ends",
            ),
            Self::PrimingTableFull => f.write_str(
                "every case of the table of the priming tasks is taken (`task.priming.max_entries`, 0 for none): withdraw an enlistment first",
            ),
            Self::PrimingFailed { code } => write!(
                f,
                "the priming task gave the fault `{}`: it is withdrawn, and the threads go on",
                code.as_str()
            ),
            Self::PrimingPanicked => f.write_str(
                "the priming task panicked: it is withdrawn, and the threads go on",
            ),
            Self::Topology(error) => fmt::Display::fmt(error, f),
            Self::SettingOutOfRange {
                setting,
                value,
                lowest,
                highest,
            } => write!(
                f,
                "`{setting}` = {value} is out of its range, {lowest} to {highest}: give a value within it"
            ),
            Self::SettingNotAChoice { setting, value } => write!(
                f,
                "`{setting}` = {value} is no choice its declaration offers: give one of them"
            ),
            Self::SettingsRefused { settings, reason } => {
                f.write_str("the settings ")?;
                for (at, setting) in settings.iter().enumerate() {
                    if at > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "`{setting}`")?;
                }
                write!(f, " are refused together: {reason}")
            }
        }
    }
}

impl std::error::Error for TaskError {}

impl From<TopologyError> for TaskError {
    fn from(error: TopologyError) -> Self {
        Self::Topology(error)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::HasErrorCode;

    use super::{TaskError, codes};

    #[test]
    fn codes_are_distinct_and_in_the_domain_task() {
        for (at, code) in codes::ALL.iter().enumerate() {
            assert_eq!(code.domain(), "task");
            assert!(codes::ALL[at + 1..].iter().all(|other| other != code));
        }
        assert_eq!(TaskError::QueueFull.code(), codes::QUEUE_FULL);
        assert!(
            TaskError::BlockingWithoutWorker
                .to_string()
                .contains("no thread")
        );
    }
}
