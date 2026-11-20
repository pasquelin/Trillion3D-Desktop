//! The classes posed through one level of `gdt-cpus` (§3.4), on the three systems where
//! it acts: macOS (classes of quality of service, measured), Linux (niceness) and Windows
//! (priority of thread), designed, not measured. Read back: under macOS, the class the
//! system reports; under Linux and Windows, what the library says was applied.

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

/// The read back of a posed class: under macOS, the class the system reports, unless the
/// class leaves the system's classes (`FixedRealtime` reads « default » there: what the
/// library applied says it); elsewhere, what the library applied.
fn read_back(class: ThreadClass, level: ThreadPriority, applied: &AppliedPriority) -> ReadBack {
    if cfg!(target_os = "macos") && class != ThreadClass::FixedRealtime {
        match super::current_class() {
            ReadBack::Exact(read) if read == class => ReadBack::Exact(class),
            ReadBack::Exact(read) | ReadBack::Differs(read) => ReadBack::Differs(read),
            ReadBack::NotReadable => applied_read_back(class, level, applied),
        }
    } else {
        applied_read_back(class, level, applied)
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

/// Poses `class` on the calling thread and reads it back.
pub(crate) fn pose(class: ThreadClass) -> Result<ClassReport, TopologyError> {
    let Some(level) = level_of(class) else {
        return Err(TopologyError::ClassRefused {
            class,
            refusal: ClassRefusal::UnavailableOnPlatform,
        });
    };
    match gdt_cpus::set_thread_priority(level) {
        Ok(applied) => Ok(ClassReport {
            requested: class,
            read_back: read_back(class, level, &applied),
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
