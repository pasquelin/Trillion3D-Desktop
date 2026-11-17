//! The class of service of the threads that compute in A7, « interactive for the user » as the
//! demand asks: posed on each thread by `gdt-cpus` (its safe interface; the call to the system,
//! `pthread_set_qos_class_self_np` on macOS, is that library's), then read back on the same
//! thread by `objc2-foundation` (`NSThread::qualityOfService`, macOS only; elsewhere the class
//! is posed and not read). A thread made by `std::thread` starts in the default class, not in
//! that of the thread that made it (seen on the reference machine): every thread that computes
//! poses the class itself, at its start.

use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The level of `gdt-cpus` that poses the interactive class: on macOS, `Highest` is the class
/// `USER_INTERACTIVE` at its own priority (read in its source, version 0.2606.1).
const LEVEL: gdt_cpus::ThreadPriority = gdt_cpus::ThreadPriority::Highest;

/// What a read can say, in the order of a tally's counts.
const READ: [&str; 7] = [
    "interactive",
    "user-initiated",
    "default",
    "utility",
    "background",
    "other",
    "not read on this system",
];

/// What the threads of one form read back after posing the class.
pub struct Tally {
    /// When the threads counted pose and read (a pool's at their start, a scope's at each
    /// pass).
    when: &'static str,
    /// Whether the threads that pose at each pass read back too: on during one untimed pass
    /// before the warm-up only, so that no timed or calibrating pass pays the read.
    reading: AtomicBool,
    read: [AtomicU64; READ.len()],
    failed: AtomicU64,
    degraded: AtomicU64,
}

impl Tally {
    pub fn new(when: &'static str) -> Tally {
        Tally {
            when,
            reading: AtomicBool::new(false),
            read: [const { AtomicU64::new(0) }; READ.len()],
            failed: AtomicU64::new(0),
            degraded: AtomicU64::new(0),
        }
    }

    /// Poses the class on the calling thread, a thread made for one pass; reads it back and
    /// counts it while the tally reads.
    pub fn pose(&self) {
        let posed = gdt_cpus::set_thread_priority(LEVEL);
        if self.reading.load(Ordering::Relaxed) {
            self.count(posed);
        }
    }

    /// Poses the class on the calling thread and reads it back: for a thread made once, whose
    /// start is outside every timed pass.
    pub fn pose_and_read(&self) {
        self.count(gdt_cpus::set_thread_priority(LEVEL));
    }

    fn count(&self, posed: gdt_cpus::Result<gdt_cpus::AppliedPriority>) {
        match posed {
            Ok(applied) if applied.degraded() => {
                self.degraded.fetch_add(1, Ordering::Relaxed);
            }
            Ok(_) => {}
            Err(_) => {
                self.failed.fetch_add(1, Ordering::Relaxed);
            }
        }
        let read = read_here();
        if let Some(slot) = READ
            .iter()
            .position(|&name| name == read)
            .and_then(|k| self.read.get(k))
        {
            slot.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Whether the threads that pose at each pass read back (one untimed pass of a case).
    pub fn reading(&self, on: bool) {
        self.reading.store(on, Ordering::Relaxed);
    }

    /// What was posed, and what the threads read back.
    pub fn summary(&self) -> Value {
        let counts: Vec<u64> = self
            .read
            .iter()
            .map(|c| c.load(Ordering::Relaxed))
            .collect();
        json!({
            "asked": READ[0],
            "posed_by": "gdt-cpus 0.2606.1, set_thread_priority(Highest)",
            "when": self.when,
            "threads_read": counts.iter().sum::<u64>(),
            "read": READ.iter().zip(&counts).filter(|(_, n)| **n > 0).map(|(name, n)| ((*name).to_owned(), json!(n))).collect::<serde_json::Map<_, _>>(),
            "pose_failed": self.failed.load(Ordering::Relaxed),
            "pose_degraded": self.degraded.load(Ordering::Relaxed),
        })
    }
}

/// The calling thread of a launch: in A7 the class read before the pose, posed and read back
/// (it computes a part in the scoped forms and takes batches in the pools of `bevy_tasks`; a
/// program launched from a terminal may already have the class, so the read after alone would
/// not prove the pose); otherwise only read, the class the system gives left as it is (one
/// thread, the demand asks for no class).
pub fn calling_thread(pose: bool) -> Value {
    if pose {
        let read_before = read_here();
        let tally = Tally::new("once, at the start of the launch, before any thread is made");
        tally.pose_and_read();
        let mut summary = tally.summary();
        summary["read_before"] = json!(read_before);
        summary["read_after"] = json!(read_here());
        summary
    } else {
        json!({ "posed": "nothing", "read": read_here() })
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

    /// A class posed by `gdt-cpus` is read back on the same thread; a thread made after it
    /// does not inherit it, which is why every thread poses its own.
    #[test]
    fn a_posed_class_reads_back_and_is_not_inherited() {
        let tally = Tally::new("test");
        let made_after = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tally.pose_and_read();
                    std::thread::scope(|inner| inner.spawn(read_here).join())
                })
                .join()
        });
        let summary = tally.summary();
        assert_eq!(summary["threads_read"], 1, "{summary}");
        if cfg!(target_os = "macos") {
            assert_eq!(summary["read"]["interactive"], 1, "{summary}");
            assert!(
                matches!(made_after, Ok(Ok(class)) if class != "interactive"),
                "{made_after:?}"
            );
        }
    }

    #[test]
    fn a_thread_made_for_a_pass_reads_only_while_the_tally_reads() {
        let tally = Tally::new("test");
        std::thread::scope(|scope| {
            scope.spawn(|| tally.pose());
        });
        assert_eq!(tally.summary()["threads_read"], 0);
        tally.reading(true);
        std::thread::scope(|scope| {
            scope.spawn(|| tally.pose());
        });
        assert_eq!(tally.summary()["threads_read"], 1);
    }
}
