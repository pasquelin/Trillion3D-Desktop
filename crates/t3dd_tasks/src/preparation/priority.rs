//! The priority a helper poses on itself at its birth (amendment 72 point 4 (a), (b) and 4 ter):
//! the class of its set, by the way of the classes of §3.4; for the set of play left to its rule,
//! the lowest priority each system lets pose without `unsafe` here — `BACKGROUND` under macOS and
//! `THREAD_PRIORITY_IDLE` under Windows through the class `idle`; `SCHED_IDLE` under Linux and
//! Android, posed by the thread itself through `thread-priority`, with the class `idle` (a niceness
//! of 19) when the system refuses it; under iOS and iPadOS the lowest priority of the normal
//! policy, which takes the thread out of the quality of service. A thread never raises its
//! priority: a class changed makes a new set (`HelperSetState::renew`). Under Linux, where the
//! group of control is delegated to the process, the helpers of play join a threaded sub-group of
//! `cpu.idle = 1`; a group not delegated is blocked and said, `SCHED_IDLE` kept.

use core::sync::atomic::Ordering;

use t3dd_topology::ThreadClass;

use super::HelperSet;
use crate::participant::{Shared, take_class_said};

/// The priority the helpers of play took, as `task.preparation.status` says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InPlayPriority {
    /// No helper of play was born yet.
    NotYet,
    /// The class the author chose, by the way of the classes.
    Class,
    /// The lowest class of the system, by the way of the classes (macOS, Windows).
    LowestClass,
    /// `SCHED_IDLE` (Linux, Android).
    IdlePolicy,
    /// `SCHED_IDLE` refused: the class `idle`, a niceness of 19.
    IdlePolicyRefused,
    /// The lowest priority of the normal policy, out of the quality of service (iOS, iPadOS).
    NormalPolicyLowest,
    /// Nothing was posed: the system refused every way.
    Refused,
}

t3dd_base::define_choice_table!(pub(crate) InPlayPriority {
    NotYet,
    Class,
    LowestClass,
    IdlePolicy,
    IdlePolicyRefused,
    NormalPolicyLowest,
    Refused
} read byte);

impl InPlayPriority {
    /// From its word.
    pub(crate) fn of(word: u8) -> Self {
        Self::from_byte(word).unwrap_or(Self::NotYet)
    }

    /// Its name.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::NotYet => "not_yet",
            Self::Class => "class",
            Self::LowestClass => "lowest_class",
            Self::IdlePolicy => "sched_idle",
            Self::IdlePolicyRefused => "sched_idle_refused_nice_19",
            Self::NormalPolicyLowest => "normal_policy_lowest",
            Self::Refused => "refused",
        }
    }
}

/// The group of control of the helpers of play (Linux).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CgroupState {
    /// Not asked: another system, the setting off, or no helper of play yet.
    NotAsked,
    /// Joined: a threaded sub-group of `cpu.idle = 1`.
    Joined,
    /// Blocked: the group of control of the process is not delegated to it.
    NotDelegated,
    /// A write was refused: `SCHED_IDLE` kept.
    Failed,
}

t3dd_base::define_choice_table!(pub(crate) CgroupState { NotAsked, Joined, NotDelegated, Failed } read byte);

impl CgroupState {
    pub(crate) fn of(word: u8) -> Self {
        Self::from_byte(word).unwrap_or(Self::NotAsked)
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::NotAsked => "not_asked",
            Self::Joined => "joined",
            Self::NotDelegated => "not_delegated",
            Self::Failed => "failed",
        }
    }
}

/// Poses the priority of a helper of `set` on the calling thread, its record at `thread_place`
/// written: the class asked, the class read back, whether it was refused.
pub(super) fn pose(shared: &Shared, set: HelperSet, thread_place: usize) {
    let state = &shared.preparation;
    match set {
        HelperSet::LoadingScreen => {
            let service = shared
                .tunables
                .class_of(crate::participant::Family::Service);
            let _posed = take_class_said(shared, thread_place, state.helper_class(service));
        }
        HelperSet::InPlay => {
            let taken = match state.in_play_class() {
                Some(class) => {
                    let (_, refused) = take_class_said(shared, thread_place, class);
                    if refused {
                        InPlayPriority::Refused
                    } else {
                        InPlayPriority::Class
                    }
                }
                None => lowest(shared, thread_place),
            };
            state
                .in_play_priority
                .store(taken.byte(), Ordering::Release);
            if taken != InPlayPriority::Class && state.tunables.cgroup_idle.load(Ordering::Relaxed)
            {
                let joined = cgroup::join();
                state.cgroup.store(joined.byte(), Ordering::Release);
            }
        }
    }
}

/// The lowest priority by the way of the classes: `idle`.
fn lowest_class(shared: &Shared, thread_place: usize, taken: InPlayPriority) -> InPlayPriority {
    let (_, refused) = take_class_said(shared, thread_place, ThreadClass::Idle);
    if refused {
        InPlayPriority::Refused
    } else {
        taken
    }
}

/// Writes the record of a thread whose priority was posed out of the way of the classes.
#[cfg(any(target_os = "linux", target_os = "android", target_os = "ios"))]
fn record_posed(shared: &Shared, thread_place: usize) {
    shared.threads.update(thread_place, |record| {
        record.requested = ThreadClass::Idle;
        record.read_back = t3dd_topology::ReadBack::NotReadable;
        record.state = crate::threads::ThreadState::Ok;
        record.refusal = None;
    });
}

/// The lowest priority of this system (the table of amendment 72 point 4 ter).
#[cfg(any(target_os = "linux", target_os = "android"))]
fn lowest(shared: &Shared, thread_place: usize) -> InPlayPriority {
    use thread_priority::{
        NormalThreadSchedulePolicy, ThreadPriority, ThreadSchedulePolicy,
        set_thread_priority_and_policy, thread_native_id, thread_schedule_policy,
    };
    let idle = ThreadSchedulePolicy::Normal(NormalThreadSchedulePolicy::Idle);
    let posed = set_thread_priority_and_policy(thread_native_id(), ThreadPriority::Min, idle);
    // After `SCHED_IDLE` the library puts the niceness back to 0, which fails for a thread that
    // inherited a higher one: the policy is read again, and `SCHED_IDLE` taken is no refusal
    // (amendment 72 point 4 (a), F-2).
    if posed.is_ok() || thread_schedule_policy().is_ok_and(|policy| policy == idle) {
        record_posed(shared, thread_place);
        return InPlayPriority::IdlePolicy;
    }
    lowest_class(shared, thread_place, InPlayPriority::IdlePolicyRefused)
}

/// The lowest priority of this system (the table of amendment 72 point 4 ter).
#[cfg(target_os = "ios")]
fn lowest(shared: &Shared, thread_place: usize) -> InPlayPriority {
    use thread_priority::{
        NormalThreadSchedulePolicy, ThreadPriority, ThreadSchedulePolicy,
        set_thread_priority_and_policy, thread_native_id,
    };
    let normal = ThreadSchedulePolicy::Normal(NormalThreadSchedulePolicy::Other);
    match set_thread_priority_and_policy(thread_native_id(), ThreadPriority::Min, normal) {
        Ok(()) => {
            record_posed(shared, thread_place);
            InPlayPriority::NormalPolicyLowest
        }
        Err(_) => InPlayPriority::Refused,
    }
}

/// The lowest priority of this system (the table of amendment 72 point 4 ter).
#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "ios")))]
fn lowest(shared: &Shared, thread_place: usize) -> InPlayPriority {
    lowest_class(shared, thread_place, InPlayPriority::LowestClass)
}

#[cfg(target_os = "linux")]
mod cgroup {
    //! The threaded sub-group of `cpu.idle = 1` (Linux, `docs.kernel.org`, « Control Group v2 »):
    //! where the group of control of the process is delegated to it, the calling thread joins it.
    //! Each step a write of a file; any refusal is said, `SCHED_IDLE` kept.

    use super::CgroupState;

    /// Fixed (format): the root of the hierarchy of the groups of control, version 2.
    const ROOT: &str = "/sys/fs/cgroup";
    /// Fixed (format): the name of the sub-group of the helpers.
    const SUBGROUP: &str = "t3dd-preparation";

    /// The group of the process, from `/proc/self/cgroup` (`0::/path`).
    fn own_group() -> Option<String> {
        let text = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        let path = text.lines().find_map(|line| line.strip_prefix("0::"))?;
        Some(format!("{ROOT}{path}"))
    }

    /// Joins the sub-group, made the first time.
    pub(super) fn join() -> CgroupState {
        let Some(group) = own_group() else {
            return CgroupState::NotDelegated;
        };
        let sub = format!("{group}/{SUBGROUP}");
        if std::fs::create_dir(&sub).is_err() && !std::path::Path::new(&sub).is_dir() {
            return CgroupState::NotDelegated;
        }
        let tid = rustix::thread::gettid().as_raw_nonzero().get();
        let steps = [
            (format!("{sub}/cgroup.type"), "threaded".to_owned()),
            (format!("{sub}/cpu.idle"), "1".to_owned()),
            (format!("{sub}/cgroup.threads"), tid.to_string()),
        ];
        for (file, value) in steps {
            if std::fs::write(&file, value).is_err() {
                return CgroupState::Failed;
            }
        }
        CgroupState::Joined
    }
}

#[cfg(not(target_os = "linux"))]
mod cgroup {
    //! No group of control the process may use here: blocked and said.

    use super::CgroupState;

    pub(super) fn join() -> CgroupState {
        // Android opens no group of control to an application: blocked and said.
        if cfg!(target_os = "android") {
            CgroupState::NotDelegated
        } else {
            CgroupState::NotAsked
        }
    }
}
