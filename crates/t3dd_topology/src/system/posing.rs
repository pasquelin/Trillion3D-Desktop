//! The classes posed through one level of `gdt-cpus` (§3.4), on the three systems where
//! it acts: macOS (classes of quality of service, measured), Linux (niceness) and Windows
//! (priority of thread), designed, not measured. Read back: the class the system reports when
//! the request landed on a class of quality of service (macOS); otherwise, what the library
//! says was applied.

use gdt_cpus::{AppliedPriority, Error, MechanismPolicy, ThreadPriority};

use crate::class::{ClassMechanism, ClassRefusal, ClassReport, ReadBack, ThreadClass};
use crate::error::TopologyError;

/// The level of `gdt-cpus` that poses `class`; `None` for a class no level carries.
fn level_of(class: ThreadClass) -> Option<ThreadPriority> {
    match class {
        ThreadClass::Critical => Some(ThreadPriority::Highest),
        ThreadClass::Prompt => Some(ThreadPriority::Normal),
        ThreadClass::Standard => Some(ThreadPriority::BelowNormal),
        ThreadClass::Economy => Some(ThreadPriority::Lowest),
        ThreadClass::Idle => Some(ThreadPriority::Background),
        ThreadClass::FixedRealtime => Some(ThreadPriority::TimeCritical),
        ThreadClass::RealtimeAudio => None,
    }
}

/// The class a level of `gdt-cpus` in effect stands for; a level between two classes reads
/// as the lower one.
fn class_of(level: ThreadPriority) -> ThreadClass {
    match level {
        ThreadPriority::TimeCritical => ThreadClass::FixedRealtime,
        ThreadPriority::Highest => ThreadClass::Critical,
        ThreadPriority::AboveNormal | ThreadPriority::Normal => ThreadClass::Prompt,
        ThreadPriority::BelowNormal => ThreadClass::Standard,
        ThreadPriority::Lowest => ThreadClass::Economy,
        ThreadPriority::Background => ThreadClass::Idle,
    }
}

/// The mechanism a request landed on.
fn mechanism_of(applied: &AppliedPriority) -> ClassMechanism {
    let mechanism = applied.mechanism();
    match mechanism.policy {
        MechanismPolicy::Qos => ClassMechanism::QualityOfService,
        MechanismPolicy::SchedRr => ClassMechanism::FixedPriority(mechanism.value),
        MechanismPolicy::Nice => ClassMechanism::Niceness(mechanism.value),
        MechanismPolicy::WinPriority => ClassMechanism::ThreadPriority(mechanism.value),
        MechanismPolicy::SchedOther => ClassMechanism::Other,
    }
}

/// What the library says was applied, as a read back.
fn applied_read_back(
    class: ThreadClass,
    level: ThreadPriority,
    applied: &AppliedPriority,
) -> ReadBack {
    if applied.degraded() || applied.effective() != level {
        ReadBack::Differs(class_of(applied.effective()))
    } else {
        ReadBack::Exact(class)
    }
}

/// The read back of a posed class, chosen by the mechanism the request landed on: a class of
/// quality of service is read back from the system (`system_class`), which says what it took,
/// whatever was asked (the fixed priority refused and replaced by the interactive class reads
/// `Critical`); any other mechanism (a fixed priority, the legacy policy of a thread that left
/// the classes, a niceness, a priority of thread) is not a class the system reports, and what
/// the library applied says it.
fn read_back(
    class: ThreadClass,
    level: ThreadPriority,
    applied: &AppliedPriority,
    system_class: impl FnOnce() -> ReadBack,
) -> ReadBack {
    if applied.mechanism().policy != MechanismPolicy::Qos {
        return applied_read_back(class, level, applied);
    }
    match system_class() {
        ReadBack::Exact(read) if read == class => ReadBack::Exact(class),
        ReadBack::Exact(read) | ReadBack::Differs(read) => ReadBack::Differs(read),
        ReadBack::NotReadable => applied_read_back(class, level, applied),
    }
}

/// Why the library refused.
fn refusal_of(error: &Error) -> ClassRefusal {
    match error {
        Error::Unsupported(_) => ClassRefusal::UnavailableOnPlatform,
        Error::PermissionDenied(_) => ClassRefusal::NotPermitted,
        _ => ClassRefusal::SystemFailed,
    }
}

std::thread_local! {
    /// Whether the calling thread read its class once (`ready_by`).
    static READIED: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// Poses `class` on the calling thread and reads it back.
pub(crate) fn pose(class: ThreadClass) -> Result<ClassReport, TopologyError> {
    pose_by(class, super::current_class)
}

/// Reads the class of the calling thread once, unless it was read so already.
pub(crate) fn ready() {
    ready_by(super::current_class);
}

/// The first read of the class of the calling thread, by `read`, once per thread (`005-ordonnanceur-de-taches/amendements/054-un-fil-lit-sa-classe-avant-de-la-changer-pour-la-premiere.md`
/// of the scheduler): what it keeps on the thread — under the Apple systems, in a build with
/// checks, the list of pools of objects of the binding, 32 bytes — is made then, never by a
/// read back after a low class that a loaded machine keeps off the cores.
fn ready_by(read: fn() -> ReadBack) {
    if !READIED.replace(true) {
        let _ = read();
    }
}

/// `pose`, the class of the thread read by `read`: at the first pose of a thread its class is
/// read before it changes (`ready_by`), at the class the thread had.
fn pose_by(class: ThreadClass, read: fn() -> ReadBack) -> Result<ClassReport, TopologyError> {
    let Some(level) = level_of(class) else {
        return Err(TopologyError::ClassRefused {
            class,
            refusal: ClassRefusal::UnavailableOnPlatform,
        });
    };
    ready_by(read);
    match gdt_cpus::set_thread_priority(level) {
        Ok(applied) => Ok(ClassReport {
            requested: class,
            read_back: read_back(class, level, &applied, read),
            mechanism: mechanism_of(&applied),
        }),
        Err(error) => Err(TopologyError::ClassRefused {
            class,
            refusal: refusal_of(&error),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    std::thread_local! {
        /// The reads of the class `counted_read` made on the thread, and the allocations of
        /// the last one.
        static READS: core::cell::Cell<(u32, u64)> = const { core::cell::Cell::new((0, 0)) };
    }

    /// The read of the class of the system, its allocations counted.
    fn counted_read() -> ReadBack {
        let mut read = ReadBack::NotReadable;
        let counted =
            t3dd_base::test_support::allocations_of!(|| read = crate::system::current_class());
        READS.with(|reads| reads.set((reads.get().0 + 1, counted)));
        read
    }

    /// At the first pose of a thread, its class is read before it changes, so that the read
    /// back that follows the change allocates nothing (`005-ordonnanceur-de-taches/amendements/054-un-fil-lit-sa-classe-avant-de-la-changer-pour-la-premiere.md` of the scheduler): a thread
    /// a loaded machine keeps off the cores right after a low class reads it back late, in the
    /// images of a steady state. On a thread of its own, born as a worker is; the last read is
    /// the one after the change where the system reads the class, the only one elsewhere.
    #[test]
    fn the_class_read_back_after_the_first_pose_allocates_nothing() {
        let (reads, last) = std::thread::spawn(|| {
            let posed = pose_by(ThreadClass::Economy, counted_read);
            assert!(posed.is_ok(), "the class economy is posed");
            READS.with(core::cell::Cell::get)
        })
        .join()
        .unwrap_or_else(|_| panic!("the thread of the case panicked"));
        assert!(reads >= 1, "the class was read");
        assert_eq!(last, 0, "the read back after the pose allocated");
    }

    /// An outcome of the library, as it gives one.
    fn outcome(requested: ThreadPriority, policy: MechanismPolicy, value: i8) -> AppliedPriority {
        let Some(applied) = AppliedPriority::from_parts(
            requested,
            requested,
            gdt_cpus::Grant::Direct,
            None,
            gdt_cpus::Mechanism { policy, value },
            None,
        ) else {
            panic!("a clean outcome");
        };
        applied
    }

    #[test]
    fn the_read_back_follows_the_mechanism() {
        let critical = ReadBack::Exact(ThreadClass::Critical);
        // The fixed priority refused and replaced by the interactive class: read back from the
        // system, which took `Critical`.
        let replaced = outcome(ThreadPriority::TimeCritical, MechanismPolicy::Qos, 4);
        assert_eq!(
            read_back(
                ThreadClass::FixedRealtime,
                ThreadPriority::TimeCritical,
                &replaced,
                || critical
            ),
            ReadBack::Differs(ThreadClass::Critical)
        );
        // A thread that left the classes, posed `Critical` again by the legacy policy: what the
        // library applied, not the « default » the system reports.
        let legacy = outcome(ThreadPriority::Highest, MechanismPolicy::SchedOther, 39);
        assert_eq!(
            read_back(
                ThreadClass::Critical,
                ThreadPriority::Highest,
                &legacy,
                || { ReadBack::Exact(ThreadClass::Standard) }
            ),
            critical
        );
        let fixed = outcome(ThreadPriority::TimeCritical, MechanismPolicy::SchedRr, 47);
        assert_eq!(
            read_back(
                ThreadClass::FixedRealtime,
                ThreadPriority::TimeCritical,
                &fixed,
                || { ReadBack::Exact(ThreadClass::Standard) }
            ),
            ReadBack::Exact(ThreadClass::FixedRealtime)
        );
        let class = outcome(ThreadPriority::Lowest, MechanismPolicy::Qos, 1);
        assert_eq!(
            read_back(ThreadClass::Economy, ThreadPriority::Lowest, &class, || {
                ReadBack::Exact(ThreadClass::Economy)
            }),
            ReadBack::Exact(ThreadClass::Economy)
        );
    }

    #[test]
    fn every_class_but_the_sound_has_a_level_and_reads_back_to_itself() {
        for class in ThreadClass::ALL {
            match level_of(class) {
                Some(level) => assert_eq!(class_of(level), class),
                None => assert_eq!(class, ThreadClass::RealtimeAudio),
            }
        }
        assert_eq!(class_of(ThreadPriority::AboveNormal), ThreadClass::Prompt);
        assert_eq!(
            refusal_of(&Error::PermissionDenied(String::new())),
            ClassRefusal::NotPermitted
        );
        assert_eq!(
            refusal_of(&Error::Unsupported(String::new())),
            ClassRefusal::UnavailableOnPlatform
        );
        assert_eq!(
            refusal_of(&Error::SystemCall(String::new())),
            ClassRefusal::SystemFailed
        );
    }
}
