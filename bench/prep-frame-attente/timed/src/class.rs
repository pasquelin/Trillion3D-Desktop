//! The class of service of a thread of part A (a waiting thread, the conductor, or a load thread),
//! posed at its birth: the highest class by `gdt-cpus` through its safe interface (the call to the
//! system, `pthread_set_qos_class_self_np` on macOS, is that library's); a POSIX policy of fixed
//! priority (`SCHED_FIFO`, `SCHED_RR`) by `thread-priority` through its safe interface (the call,
//! `pthread_setschedparam`, is that library's; `002-boucle-d-image` A22.7, way A4'), the policy
//! and its priority read back by the same library. The class is then read back on the same thread
//! by the one reading of the benches (`bench_runner::thread_class`, macOS only; elsewhere the class
//! is posed and not read).
//! The same path as `bench/prep-ecs/loops/src/class.rs`. The waiting threads are made by the timed
//! program, as the engine makes its conductor: a thread made by `std::thread` starts in the class
//! the system gives a new thread, which `unset` keeps, and not in that of the thread that made it.

use crate::fields::{self, CRITICAL, FIFO, ROUND_ROBIN, UNSET};
use serde_json::{Value, json};

/// The level of `gdt-cpus` that poses the highest class: on macOS, `Highest` is the class
/// `USER_INTERACTIVE` at its own priority (read in its source), the path of the class `critical`
/// of `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`.
const HIGHEST: gdt_cpus::ThreadPriority = gdt_cpus::ThreadPriority::Highest;

/// Poses the class `asked` on the calling thread, just born, and reads it back: what was asked,
/// the class read at birth, what `gdt-cpus` applied and whether it was degraded, the class read
/// after. `unset` poses nothing and only reads.
pub fn pose_at_birth(asked: &str) -> Result<Value, String> {
    let read_at_birth = bench_runner::thread_class();
    match asked {
        UNSET => {
            Ok(json!({ fields::ASKED: UNSET, "posed": "nothing", "read_at_birth": read_at_birth }))
        }
        CRITICAL => {
            let applied = gdt_cpus::set_thread_priority(HIGHEST)
                .map_err(|e| format!("the class {CRITICAL}: {e}"))?;
            let read_after = bench_runner::thread_class();
            Ok(json!({
                fields::ASKED: CRITICAL,
                "posed_by": "gdt-cpus, set_thread_priority(Highest)",
                "applied": format!("{applied:?}"),
                fields::DEGRADED: applied.degraded() || !reads_as_the_highest(read_after),
                "read_at_birth": read_at_birth,
                "read_after": read_after,
            }))
        }
        FIFO | ROUND_ROBIN => fixed_priority(asked, read_at_birth),
        _ => Err(bench_runner::unknown_among(
            fields::CLASS,
            asked,
            &format!("{UNSET}, {CRITICAL}, {FIFO}, {ROUND_ROBIN}"),
        )),
    }
}

/// Whether the class `read` back is the highest, the one posed; a system where the class is not read
/// says nothing against the pose.
fn reads_as_the_highest(read: &str) -> bool {
    read == bench_runner::CLASS_NAMES[0] || read == bench_runner::CLASS_NOT_READ
}

/// Poses the POSIX policy `asked` (`fifo` or `round-robin`) at the highest priority of that policy
/// on the calling thread, then reads the policy and the priority back. A policy read back other
/// than the one asked is a degraded pose: the rules give it no verdict.
#[cfg(unix)]
fn fixed_priority(asked: &str, read_at_birth: &str) -> Result<Value, String> {
    use thread_priority::{
        RealtimeThreadSchedulePolicy, ThreadPriority, ThreadSchedulePolicy,
        set_thread_priority_and_policy, thread_native_id, thread_schedule_policy_param,
    };
    let realtime = if asked == FIFO {
        RealtimeThreadSchedulePolicy::Fifo
    } else {
        RealtimeThreadSchedulePolicy::RoundRobin
    };
    let policy = ThreadSchedulePolicy::Realtime(realtime);
    let thread = thread_native_id();
    set_thread_priority_and_policy(thread, ThreadPriority::Max, policy)
        .map_err(|e| pose_refused(asked, &e))?;
    let (read, params) = thread_schedule_policy_param(thread)
        .map_err(|e| format!("the class {asked}, read back: {e:?}"))?;
    Ok(json!({
        fields::ASKED: asked,
        "posed_by": format!("thread-priority, set_thread_priority_and_policy(Max, {policy:?})"),
        "policy_read_after": format!("{read:?}"),
        "priority_read_after": params.sched_priority,
        fields::DEGRADED: read != policy,
        "read_at_birth": read_at_birth,
        "read_after": bench_runner::thread_class(),
    }))
}

/// The words of a pose that the system refused for lack of rights (`EPERM`, as Linux answers a
/// process without the rights to a policy of fixed priority): a result of the system, not a fault
/// of the bench.
#[cfg(unix)]
const REFUSED_BY_THE_SYSTEM: &str = "refused by the system: permission denied";

/// The error of a pose of the policy `asked` that failed; a refusal for lack of rights says so.
#[cfg(unix)]
fn pose_refused(asked: &str, e: &thread_priority::Error) -> String {
    let denied = matches!(e, thread_priority::Error::OS(code)
        if std::io::Error::from_raw_os_error(*code).kind() == std::io::ErrorKind::PermissionDenied);
    if denied {
        format!("the class {asked}: {REFUSED_BY_THE_SYSTEM} ({e:?})")
    } else {
        format!("the class {asked}: {e:?}")
    }
}

/// No POSIX policy outside Unix: the class is refused, and the launch stops.
#[cfg(not(unix))]
fn fixed_priority(asked: &str, _read_at_birth: &str) -> Result<Value, String> {
    Err(format!(
        "the class {asked} is a POSIX policy: not on this system"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    /// The highest class is read back on the thread that posed it; a thread made after it starts
    /// in the class of any new thread, read on a new thread before the pose, not in the posed one.
    #[test]
    fn the_highest_class_reads_back_and_is_not_inherited() {
        let fresh = thread::scope(|scope| scope.spawn(bench_runner::thread_class).join());
        let seen = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let posed = pose_at_birth(CRITICAL);
                    let made_after =
                        thread::scope(|inner| inner.spawn(bench_runner::thread_class).join());
                    (posed, made_after)
                })
                .join()
        });
        let (Ok(fresh), Ok((Ok(posed), Ok(made_after)))) = (fresh, seen) else {
            panic!("the class could not be posed or read");
        };
        assert_eq!(posed["asked"], CRITICAL);
        assert_eq!(made_after, fresh);
        if cfg!(target_os = "macos") {
            assert_eq!(posed["read_after"], "interactive", "{posed}");
        }
    }

    /// A class read back other than the highest is a degraded pose, whatever the library says.
    #[test]
    fn a_pose_read_back_lower_is_degraded() {
        assert!(reads_as_the_highest("interactive"));
        assert!(reads_as_the_highest(bench_runner::CLASS_NOT_READ));
        assert!(!reads_as_the_highest("default"));
    }

    #[test]
    fn unset_poses_nothing_and_an_unknown_class_is_refused() {
        let read = thread::scope(|scope| scope.spawn(|| pose_at_birth(UNSET)).join());
        assert!(
            matches!(read, Ok(Ok(ref v)) if v["posed"] == "nothing"),
            "{read:?}"
        );
        assert!(pose_at_birth("standard").is_err());
    }

    /// A pose of `asked` (policy `policy`) checked against the priority of a new thread `fresh`:
    /// read back as asked, or refused by the system for lack of rights, a valid result.
    #[cfg(unix)]
    fn check_fixed_pose(asked: &str, policy: &str, fresh: i32, posed: &Result<Value, String>) {
        let posed = match posed {
            Ok(posed) => posed,
            Err(refusal) if refusal.contains(REFUSED_BY_THE_SYSTEM) => return,
            Err(e) => panic!("the policy {asked} could not be posed: {e}"),
        };
        assert_eq!(posed[fields::DEGRADED], false, "{posed}");
        assert!(
            posed["policy_read_after"]
                .as_str()
                .is_some_and(|p| p.contains(policy)),
            "{posed}"
        );
        assert!(
            posed["priority_read_after"]
                .as_i64()
                .is_some_and(|p| p > i64::from(fresh)),
            "{posed}"
        );
    }

    /// A POSIX policy of fixed priority is posed and read back as asked, not degraded, at a
    /// priority above that of a new thread; a system that refuses it to a process without the
    /// rights gives a valid result too.
    #[cfg(unix)]
    #[test]
    fn a_fixed_priority_policy_reads_back_as_asked() {
        for (asked, policy) in [(FIFO, "Fifo"), (ROUND_ROBIN, "RoundRobin")] {
            let fresh = thread::scope(|scope| {
                scope
                    .spawn(|| {
                        thread_priority::thread_schedule_policy_param(
                            thread_priority::thread_native_id(),
                        )
                        .map(|(_, p)| p.sched_priority)
                    })
                    .join()
            });
            let posed = thread::scope(|scope| scope.spawn(|| pose_at_birth(asked)).join());
            let (Ok(Ok(fresh)), Ok(posed)) = (fresh, posed) else {
                panic!("the policy {asked} could not be posed or read");
            };
            check_fixed_pose(asked, policy, fresh, &posed);
        }
    }

    /// A system that refuses a policy of fixed priority to a process without the rights (`EPERM`,
    /// as Linux does) gives a valid result: the pose is refused, and the check accepts it.
    #[cfg(unix)]
    #[test]
    fn a_refusal_of_the_system_is_a_valid_result() {
        let denied = (1..=i32::from(u8::MAX)).find(|&code| {
            std::io::Error::from_raw_os_error(code).kind() == std::io::ErrorKind::PermissionDenied
        });
        let Some(denied) = denied else {
            panic!("no code of the system says permission denied");
        };
        let refused = Err(pose_refused(FIFO, &thread_priority::Error::OS(denied)));
        check_fixed_pose(FIFO, "Fifo", 0, &refused);
        let other = Err(pose_refused(
            FIFO,
            &thread_priority::Error::Priority("other"),
        ));
        assert!(
            std::panic::catch_unwind(|| check_fixed_pose(FIFO, "Fifo", 0, &other)).is_err(),
            "an error other than a refusal is not a valid result"
        );
    }
}
