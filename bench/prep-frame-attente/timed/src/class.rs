//! The class of service of a waiting thread of part A (a conductor), posed at its birth: by
//! `gdt-cpus` through its safe interface (the call to the system, `pthread_set_qos_class_self_np`
//! on macOS, is that library's), then read back on the same thread by `objc2-foundation`
//! (`NSThread::qualityOfService`, macOS only; elsewhere the class is posed and not read). The
//! same path as `bench/prep-ecs/loops/src/class.rs`. The waiting threads are made by the timed
//! program, as the engine makes its conductor: a thread made by `std::thread` starts in the
//! class the system gives a new thread, which `unset` keeps, and not in that of the thread that
//! made it.

use serde_json::{Value, json};

/// The classes a waiting thread may take: none posed, the class of a new thread; or the highest
/// class of the platform.
pub const UNSET: &str = "unset";
pub const CRITICAL: &str = "critical";

/// The level of `gdt-cpus` that poses the highest class: on macOS, `Highest` is the class
/// `USER_INTERACTIVE` at its own priority (read in its source), the path of the class `critical`
/// of `ordonnanceur.md`.
const HIGHEST: gdt_cpus::ThreadPriority = gdt_cpus::ThreadPriority::Highest;

/// Poses the class `asked` on the calling thread, just born, and reads it back: what was asked,
/// the class read at birth, what `gdt-cpus` applied and whether it was degraded, the class read
/// after. `unset` poses nothing and only reads.
pub fn pose_at_birth(asked: &str) -> Result<Value, String> {
    let read_at_birth = read_here();
    match asked {
        UNSET => Ok(json!({ "asked": UNSET, "posed": "nothing", "read_at_birth": read_at_birth })),
        CRITICAL => {
            let applied = gdt_cpus::set_thread_priority(HIGHEST)
                .map_err(|e| format!("the class {CRITICAL}: {e}"))?;
            Ok(json!({
                "asked": CRITICAL,
                "posed_by": "gdt-cpus, set_thread_priority(Highest)",
                "applied": format!("{applied:?}"),
                "degraded": applied.degraded(),
                "read_at_birth": read_at_birth,
                "read_after": read_here(),
            }))
        }
        _ => Err(format!("unknown class '{asked}': {UNSET} or {CRITICAL}")),
    }
}

/// The class of the calling thread, as the system reports it.
#[cfg(target_os = "macos")]
pub fn read_here() -> &'static str {
    use objc2_foundation::{NSQualityOfService, NSThread};
    objc2::rc::autoreleasepool(|_| match NSThread::currentThread().qualityOfService() {
        NSQualityOfService::UserInteractive => "interactive",
        NSQualityOfService::UserInitiated => "user-initiated",
        NSQualityOfService::Default => "default",
        NSQualityOfService::Utility => "utility",
        NSQualityOfService::Background => "background",
        _ => "other",
    })
}

/// The class is not read outside macOS.
#[cfg(not(target_os = "macos"))]
pub fn read_here() -> &'static str {
    "not read on this system"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    /// The highest class is read back on the thread that posed it; a thread made after it starts
    /// in the class of any new thread, read on a new thread before the pose, not in the posed one.
    #[test]
    fn the_highest_class_reads_back_and_is_not_inherited() {
        let fresh = thread::scope(|scope| scope.spawn(read_here).join());
        let seen = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let posed = pose_at_birth(CRITICAL);
                    let made_after = thread::scope(|inner| inner.spawn(read_here).join());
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

    #[test]
    fn unset_poses_nothing_and_an_unknown_class_is_refused() {
        let read = thread::scope(|scope| scope.spawn(|| pose_at_birth(UNSET)).join());
        assert!(
            matches!(read, Ok(Ok(ref v)) if v["posed"] == "nothing"),
            "{read:?}"
        );
        assert!(pose_at_birth("standard").is_err());
    }
}
