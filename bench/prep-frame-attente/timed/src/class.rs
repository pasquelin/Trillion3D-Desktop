//! The class of service of the waiting thread of part A (the conductor), when the settings ask
//! for one: posed by `gdt-cpus` through its safe interface (the call to the system,
//! `pthread_set_qos_class_self_np` on macOS, is that library's), then read back on the same
//! thread by `objc2-foundation` (`NSThread::qualityOfService`, macOS only; elsewhere the class is
//! posed and not read). The same path as `bench/prep-ecs/loops/src/class.rs`. A thread made by
//! `std::thread` starts in the default class, not in that of the thread that made it: posing the
//! class on the waiting thread leaves the load threads in theirs.

use serde_json::{Value, json};

/// The classes the setting may name: none posed, the thread keeps the class the system gives it
/// (the published measure), or the highest class of the platform.
pub const UNSET: &str = "unset";
pub const CRITICAL: &str = "critical";

/// The level of `gdt-cpus` that poses the highest class: on macOS, `Highest` is the class
/// `USER_INTERACTIVE` at its own priority (read in its source, version 0.2606.1), the path of
/// the class `critical` of `ordonnanceur.md`.
const HIGHEST: gdt_cpus::ThreadPriority = gdt_cpus::ThreadPriority::Highest;

/// Poses the class `asked` on the calling thread and reads it back; what was asked, read before,
/// applied and read after. `unset` poses nothing and only reads.
pub fn pose_here(asked: &str) -> Result<Value, String> {
    let read_before = read_here();
    match asked {
        UNSET => Ok(json!({ "asked": UNSET, "posed": "nothing", "read": read_before })),
        CRITICAL => {
            let applied = gdt_cpus::set_thread_priority(HIGHEST)
                .map_err(|e| format!("the class {CRITICAL}: {e}"))?;
            Ok(json!({
                "asked": CRITICAL,
                "posed_by": "gdt-cpus 0.2606.1, set_thread_priority(Highest)",
                "applied": format!("{applied:?}"),
                "degraded": applied.degraded(),
                "read_before": read_before,
                "read_after": read_here(),
            }))
        }
        _ => Err(format!("unknown class '{asked}': {UNSET} or {CRITICAL}")),
    }
}

/// The class of the calling thread, as the system reports it.
#[cfg(target_os = "macos")]
fn read_here() -> &'static str {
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
fn read_here() -> &'static str {
    "not read on this system"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The highest class is read back on the thread that posed it, and a thread made after it
    /// does not inherit it: the load threads keep theirs.
    #[test]
    fn the_highest_class_reads_back_and_is_not_inherited() {
        let seen = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let posed = pose_here(CRITICAL);
                    let made_after = std::thread::scope(|inner| inner.spawn(read_here).join());
                    (posed, made_after)
                })
                .join()
        });
        let Ok((Ok(posed), Ok(made_after))) = seen else {
            panic!("the class could not be posed or read");
        };
        assert_eq!(posed["asked"], CRITICAL);
        if cfg!(target_os = "macos") {
            assert_eq!(posed["read_after"], "interactive", "{posed}");
            assert_ne!(made_after, "interactive");
        }
    }

    #[test]
    fn unset_poses_nothing_and_an_unknown_class_is_refused() {
        let read = std::thread::scope(|scope| scope.spawn(|| pose_here(UNSET)).join());
        assert!(
            matches!(read, Ok(Ok(ref v)) if v["posed"] == "nothing"),
            "{read:?}"
        );
        assert!(pose_here("standard").is_err());
    }
}
