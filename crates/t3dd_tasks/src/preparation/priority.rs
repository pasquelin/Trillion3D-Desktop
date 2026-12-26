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
    /// The group of the process hands domain controllers to its children (`memory`, `io`…): a
    /// threaded sub-group cannot join it (« Control Group v2 », thread mode); `SCHED_IDLE` kept.
    DomainControllers,
}

t3dd_base::define_choice_table!(pub(crate) CgroupState {
    NotAsked,
    Joined,
    NotDelegated,
    Failed,
    DomainControllers
} read byte);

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
            Self::DomainControllers => "domain_controllers",
        }
    }
}

/// Poses the priority of a helper of `set` on the calling thread, its record at `thread_place`
/// written: the class asked, the class read back, whether it was refused.
pub(super) fn pose(shared: &Shared, set: HelperSet, thread_place: usize, group: Option<Group>) {
    let state = &shared.preparation;
    match set {
        HelperSet::LoadingScreen => {
            let class = state.class_of(set).unwrap_or_else(|| {
                shared
                    .tunables
                    .class_of(crate::participant::Family::Service)
            });
            let _posed = take_class_said(shared, thread_place, class);
        }
        HelperSet::InPlay => {
            let taken = match state.class_of(set) {
                Some(class) => take_class(shared, thread_place, class, InPlayPriority::Class),
                None => lowest(shared, thread_place),
            };
            state
                .in_play_priority
                .store(taken.byte(), Ordering::Release);
            if let Some(group) = group {
                let joined = group.map_or_else(|refused| refused, cgroup::Entry::join);
                state.cgroup.store(joined.byte(), Ordering::Release);
            }
        }
    }
}

/// The entry of a helper in the group of `cpu.idle`, made ready, or what refused it.
pub(super) type Group = Result<cgroup::Entry, CgroupState>;

/// Makes ready the entry of the calling helper of `set` in the group of `cpu.idle`, `None` when it
/// joins none: the group goes with the lowest priority — the rule of the set, not what the system
/// gave (amendment 76 point 13). Called before `pose`: it reads files, makes the group and
/// allocates, and a thread that took the lowest class may do so much later, in the middle of the
/// images. The entry itself is one write.
pub(super) fn ready_group(shared: &Shared, set: HelperSet) -> Option<Group> {
    let state = &shared.preparation;
    let asked = set == HelperSet::InPlay
        && state.class_of(set).is_none()
        && state.tunables.cgroup_idle.load(Ordering::Relaxed);
    asked.then(cgroup::ready)
}

/// Takes `class` by the way of the classes: `taken` when posed, `Refused` when refused.
fn take_class(
    shared: &Shared,
    thread_place: usize,
    class: ThreadClass,
    taken: InPlayPriority,
) -> InPlayPriority {
    let (_, refused) = take_class_said(shared, thread_place, class);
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
    take_class(
        shared,
        thread_place,
        ThreadClass::Idle,
        InPlayPriority::IdlePolicyRefused,
    )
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
    take_class(
        shared,
        thread_place,
        ThreadClass::Idle,
        InPlayPriority::LowestClass,
    )
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod cgroup {
    //! The threaded sub-group of `cpu.idle = 1` (Linux, `docs.kernel.org`, « Control Group v2 »):
    //! where the group of control of the process is delegated to it, the calling thread joins it.
    //! The sub-group is made once per process; each helper then writes its own thread only. Any
    //! refusal is said, `SCHED_IDLE` kept. Android is read as Linux: a group it does not open to
    //! the application is found not delegated.

    use std::fs::File;
    use std::io::Write;
    use std::sync::OnceLock;
    use std::sync::atomic::AtomicBool;

    use super::CgroupState;

    /// Fixed (format): the root of the hierarchy of the groups of control, version 2.
    const ROOT: &str = "/sys/fs/cgroup";
    /// Fixed (format): the name of the sub-group of the helpers.
    const SUBGROUP: &str = "t3dd-preparation";

    /// The file of the sub-group its threads are written to, made once; the refusal otherwise.
    static THREADS_FILE: OnceLock<Result<String, CgroupState>> = OnceLock::new();

    /// The group of the process, from `/proc/self/cgroup` (`0::/path`).
    fn own_group() -> Option<String> {
        let text = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        let path = text.lines().find_map(|line| line.strip_prefix("0::"))?;
        Some(format!("{ROOT}{path}"))
    }

    /// Makes the sub-group: threaded, its controller `cpu` turned on by its parent, of
    /// `cpu.idle = 1`; its file of threads. A parent that hands domain controllers to its
    /// children cannot host a threaded child — « Control Group v2 », thread mode: « When the
    /// parent is an unthreaded domain, it must not have any domain controllers enabled » —: said,
    /// never forced (amendment 76, round 4 M7).
    fn made() -> Result<String, CgroupState> {
        let group = own_group().ok_or(CgroupState::NotDelegated)?;
        super::make_subgroup(std::path::Path::new(&group), SUBGROUP, &CPU_ADDED)
            .map(|threads| threads.to_string_lossy().into_owned())
    }

    /// Whether this process turned `cpu` on for the children of its group: what the stop turns
    /// off again.
    static CPU_ADDED: AtomicBool = AtomicBool::new(false);

    /// The stop, once its helpers left: the sub-group, empty, is removed — a sub-group still held
    /// by a thread refuses, and stays —, and `cpu` turned off again if this process turned it on.
    pub(super) fn remove() {
        if let Some(Ok(threads)) = THREADS_FILE.get()
            && let Some(sub) = std::path::Path::new(threads).parent()
        {
            super::remove_subgroup(sub, &CPU_ADDED);
        }
    }

    /// What the entry of a thread in the sub-group needs, made ready by that thread.
    pub(in crate::preparation) struct Entry {
        /// The file of the sub-group its threads are written to, open.
        threads: File,
        /// The number of the thread, as the file takes it.
        tid: String,
    }

    impl Entry {
        /// The thread that made the entry ready joins the sub-group: one write, no allocation.
        pub(super) fn join(mut self) -> CgroupState {
            if self.threads.write_all(self.tid.as_bytes()).is_err() {
                return CgroupState::Failed;
            }
            CgroupState::Joined
        }
    }

    /// Makes ready the entry of the calling thread in the sub-group, made the first time.
    pub(super) fn ready() -> Result<Entry, CgroupState> {
        let kept = THREADS_FILE
            .get_or_init(made)
            .as_ref()
            .map_err(|refused| *refused)?;
        // Removed by the stop of a scheduler before, in this process: made again, and the path
        // it gives taken — the group of the process may have moved since (amendment 76, round 3
        // point 6).
        let missing = std::path::Path::new(kept)
            .parent()
            .is_some_and(|sub| !sub.is_dir());
        let remade;
        let threads = if missing {
            remade = made()?;
            &remade
        } else {
            kept
        };
        let tid = rustix::thread::gettid().as_raw_nonzero().get();
        let threads = File::options()
            .write(true)
            .open(threads)
            .map_err(|_| CgroupState::Failed)?;
        Ok(Entry {
            threads,
            tid: tid.to_string(),
        })
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
mod cgroup {
    //! No group of control on this system: not asked.

    use super::CgroupState;

    /// No entry on this system.
    pub(in crate::preparation) enum Entry {}

    impl Entry {
        pub(super) fn join(self) -> CgroupState {
            match self {}
        }
    }

    pub(super) fn ready() -> Result<Entry, CgroupState> {
        Err(CgroupState::NotAsked)
    }

    pub(super) fn remove() {}
}

/// Fixed (format): the controllers of thread mode (« Control Group v2 »: `cpu`, `cpuset`,
/// `perf_event`, `pids`); every other one is a domain controller.
#[cfg(any(target_os = "linux", target_os = "android", test))]
const THREADED_CONTROLLERS: &[&str] = &["cpu", "cpuset", "perf_event", "pids"];

/// Whether the text of a `cgroup.subtree_control` turns a domain controller on for the children.
#[cfg(any(target_os = "linux", target_os = "android", test))]
fn domain_controllers_in(control: &str) -> bool {
    control
        .split_whitespace()
        .any(|controller| !THREADED_CONTROLLERS.contains(&controller))
}

/// Fixed (format): the file of a group that turns controllers on for its children.
#[cfg(any(target_os = "linux", target_os = "android", test))]
const SUBTREE_CONTROL: &str = "cgroup.subtree_control";
/// Fixed (format): the controller of the sub-group, and what turns it on and off.
#[cfg(any(target_os = "linux", target_os = "android", test))]
const CPU: &str = "cpu";
#[cfg(any(target_os = "linux", target_os = "android", test))]
const CPU_ON: &str = "+cpu";
#[cfg(any(target_os = "linux", target_os = "android", test))]
const CPU_OFF: &str = "-cpu";

/// Makes the sub-group `name` of `group`: threaded, its controller `cpu` turned on by `group` —
/// only when it was off, `cpu_added` then raised —, of `cpu.idle = 1`; its file of threads. A
/// parent that hands domain controllers to its children cannot host a threaded child —
/// « Control Group v2 », thread mode: « When the parent is an unthreaded domain, it must not have
/// any domain controllers enabled » —: said, never forced (amendment 76, round 4 M7). A write
/// refused leaves nothing behind: the sub-group removed, `cpu` turned off again if it was turned
/// on here (round 5 point 6).
#[cfg(any(target_os = "linux", target_os = "android", test))]
fn make_subgroup(
    group: &std::path::Path,
    name: &str,
    cpu_added: &core::sync::atomic::AtomicBool,
) -> Result<std::path::PathBuf, CgroupState> {
    let control_file = group.join(SUBTREE_CONTROL);
    let control = std::fs::read_to_string(&control_file).map_err(|_| CgroupState::NotDelegated)?;
    if domain_controllers_in(&control) {
        return Err(CgroupState::DomainControllers);
    }
    let cpu_on = control
        .split_whitespace()
        .any(|controller| controller == CPU);
    let sub = group.join(name);
    if std::fs::create_dir(&sub).is_err() && !sub.is_dir() {
        return Err(CgroupState::NotDelegated);
    }
    let mut added_here = false;
    let mut made = std::fs::write(sub.join("cgroup.type"), "threaded").is_ok();
    if made && !cpu_on {
        made = std::fs::write(&control_file, CPU_ON).is_ok();
        added_here = made;
        if made {
            cpu_added.store(true, Ordering::Release);
        }
    }
    made = made && std::fs::write(sub.join("cpu.idle"), "1").is_ok();
    if !made {
        // A sub-group that cannot serve leaves no folder behind, nor a controller turned on.
        let _ = std::fs::remove_dir(&sub);
        if added_here && std::fs::write(&control_file, CPU_OFF).is_ok() {
            cpu_added.store(false, Ordering::Release);
        }
        return Err(CgroupState::Failed);
    }
    Ok(sub.join("cgroup.threads"))
}

/// Removes the sub-group `sub`, empty — one still held by a thread refuses, and stays —; removed,
/// `cpu` is turned off again in its parent if this process turned it on (`cpu_added`).
#[cfg(any(target_os = "linux", target_os = "android", test))]
fn remove_subgroup(sub: &std::path::Path, cpu_added: &core::sync::atomic::AtomicBool) {
    if std::fs::remove_dir(sub).is_err() {
        return;
    }
    if let Some(group) = sub.parent()
        && cpu_added.load(Ordering::Acquire)
        && std::fs::write(group.join(SUBTREE_CONTROL), CPU_OFF).is_ok()
    {
        cpu_added.store(false, Ordering::Release);
    }
}

/// The stop, once the helpers left: the sub-group of `cpu.idle`, if one was made, removed.
pub(super) fn after_stop() {
    cgroup::remove();
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::AtomicBool;

    use super::*;

    /// A parent that hands a domain controller to its children cannot host the threaded sub-group:
    /// said (amendment 76, round 4 M7).
    /// Fault planted: every controller taken for one of thread mode, the sub-group made under `memory`
    /// and refused by the kernel.
    #[test]
    fn domain_controllers_are_told_apart() {
        assert!(!domain_controllers_in("cpu pids\n"));
        assert!(!domain_controllers_in(""));
        assert!(domain_controllers_in("cpu memory\n"));
        assert!(domain_controllers_in("io"));
    }

    /// A thread whose niceness was raised before — the reset of the library to 0 after
    /// `SCHED_IDLE` then fails —: its policy read back says `SCHED_IDLE`, and the failure of the
    /// niceness is no refusal (`failed_nice_after_idle_policy_is_not_a_refusal`, amendment 72
    /// point 4 (a), F-2). Fault planted: the error of the library taken for a refusal, the class
    /// `idle` posed in its place. Linux only, run by the CI.
    #[cfg(target_os = "linux")]
    #[test]
    fn failed_nice_after_idle_policy_is_not_a_refusal() {
        let scheduler = crate::Scheduler::start(
            &crate::SchedulerConfig::for_tests(1, 1),
            &t3dd_topology::test_support::one_level_machine(2),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let shared = std::sync::Arc::clone(&scheduler.shared);
        let taken = std::thread::spawn(move || {
            // The niceness raised to its highest: lowering it back is refused without privilege.
            let raised =
                thread_priority::set_current_thread_priority(thread_priority::ThreadPriority::Min);
            assert!(raised.is_ok(), "{raised:?}");
            lowest(&shared, usize::MAX)
        })
        .join()
        .unwrap_or_else(|_| panic!("the thread of the test panicked"));
        assert_eq!(taken, InPlayPriority::IdlePolicy);
    }

    /// A scratch group of control in the folder of the system for temporary files: its
    /// `cgroup.subtree_control` holding `control`.
    fn scratch_group(name: &str, control: &str) -> std::path::PathBuf {
        let group = std::env::temp_dir().join(format!("t3dd-cgroup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&group);
        assert!(std::fs::create_dir_all(&group).is_ok());
        assert!(std::fs::write(group.join(SUBTREE_CONTROL), control).is_ok());
        group
    }

    /// `cpu` turned on by the making of the sub-group is turned off again when a write fails, and
    /// at the removal; already on, it is never written (amendment 76, round 5 point 6). Fault
    /// planted: `+cpu` written and never taken back.
    #[test]
    fn the_cpu_controller_turned_on_is_turned_off_again() {
        let control = |group: &std::path::Path| {
            std::fs::read_to_string(group.join(SUBTREE_CONTROL)).unwrap_or_default()
        };
        // A write refused: `cpu.idle` a folder.
        let failing = scratch_group("failing", "");
        assert!(std::fs::create_dir_all(failing.join("sub").join("cpu.idle")).is_ok());
        let added = AtomicBool::new(false);
        assert_eq!(
            make_subgroup(&failing, "sub", &added).err(),
            Some(CgroupState::Failed)
        );
        assert_eq!(control(&failing), CPU_OFF, "`cpu` left on after a failure");
        assert!(!added.load(Ordering::Acquire));
        // Made, then removed.
        let made = scratch_group("made", "");
        let added = AtomicBool::new(false);
        assert!(make_subgroup(&made, "sub", &added).is_ok());
        assert_eq!(control(&made), CPU_ON);
        assert!(added.load(Ordering::Acquire));
        for file in ["cgroup.type", "cpu.idle"] {
            assert!(std::fs::remove_file(made.join("sub").join(file)).is_ok());
        }
        remove_subgroup(&made.join("sub"), &added);
        assert_eq!(control(&made), CPU_OFF, "`cpu` left on after the removal");
        // Already on: never written, never turned off.
        let on = scratch_group("on", "cpu pids");
        let added = AtomicBool::new(false);
        assert!(make_subgroup(&on, "sub", &added).is_ok());
        assert!(!added.load(Ordering::Acquire));
        assert_eq!(control(&on), "cpu pids");
        for group in [failing, made, on] {
            assert!(std::fs::remove_dir_all(group).is_ok());
        }
    }

    /// Each state of the group of control is said by its own name (`blocked_idle_policy_is_said`,
    /// amendment 72 point 4 ter).
    /// Fault planted: two states said by one name.
    #[test]
    fn each_state_of_the_group_is_said() {
        let names: Vec<&str> = CgroupState::ALL.iter().map(|state| state.name()).collect();
        assert_eq!(
            names,
            [
                "not_asked",
                "joined",
                "not_delegated",
                "failed",
                "domain_controllers"
            ]
        );
        for state in CgroupState::ALL {
            assert_eq!(CgroupState::of(state.byte()), state);
        }
    }
}
