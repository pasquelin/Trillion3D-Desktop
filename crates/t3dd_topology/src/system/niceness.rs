//! Android (amendment 3, point 3): the class of a thread posed and read back by its
//! niceness, through the safe functions of `rustix` (`thread::gettid`,
//! `process::setpriority_process`, `process::getpriority_process`): the kernel of Android
//! is Linux, where a priority of process given a thread's number sets that thread. The
//! niceness of each class is the one §3.4 gives under Linux. Designed, not measured: Android
//! is not run here; the table is played by the tests of every system.

use crate::class::ThreadClass;

/// The niceness of `Critical` (§3.4, Linux column).
const CRITICAL_NICENESS: i32 = -10;
/// The niceness of `Prompt`.
const PROMPT_NICENESS: i32 = 0;
/// The niceness of `Standard`.
const STANDARD_NICENESS: i32 = 5;
/// The niceness of `Economy`.
const ECONOMY_NICENESS: i32 = 10;
/// The niceness of `Idle`.
const IDLE_NICENESS: i32 = 19;
/// The niceness of `FixedRealtime`: the strongest a process may ask.
const FIXED_REALTIME_NICENESS: i32 = -20;

/// The niceness that poses `class`; `None` for the class of the sound, which no niceness
/// carries.
pub(crate) fn niceness_of(class: ThreadClass) -> Option<i32> {
    match class {
        ThreadClass::Critical => Some(CRITICAL_NICENESS),
        ThreadClass::Prompt => Some(PROMPT_NICENESS),
        ThreadClass::Standard => Some(STANDARD_NICENESS),
        ThreadClass::Economy => Some(ECONOMY_NICENESS),
        ThreadClass::Idle => Some(IDLE_NICENESS),
        ThreadClass::FixedRealtime => Some(FIXED_REALTIME_NICENESS),
        ThreadClass::RealtimeAudio => None,
    }
}

/// The class a niceness stands for: the strongest class whose niceness is at or above it (a
/// niceness between two classes reads as the lower one).
pub(crate) fn class_of_niceness(niceness: i32) -> ThreadClass {
    if niceness <= FIXED_REALTIME_NICENESS {
        ThreadClass::FixedRealtime
    } else if niceness <= CRITICAL_NICENESS {
        ThreadClass::Critical
    } else if niceness <= PROMPT_NICENESS {
        ThreadClass::Prompt
    } else if niceness <= STANDARD_NICENESS {
        ThreadClass::Standard
    } else if niceness <= ECONOMY_NICENESS {
        ThreadClass::Economy
    } else {
        ThreadClass::Idle
    }
}

/// What the niceness `niceness` of a thread reads back as: `Exact` only for the niceness of
/// a class, `Differs` with the class it stands for otherwise (amendment 3, point 16).
pub(crate) fn read_back_of_niceness(niceness: i32) -> crate::class::ReadBack {
    let class = class_of_niceness(niceness);
    if niceness_of(class) == Some(niceness) {
        crate::class::ReadBack::Exact(class)
    } else {
        crate::class::ReadBack::Differs(class)
    }
}

/// The posing and the reading on the live thread.
#[cfg(target_os = "android")]
pub(crate) mod live {
    use rustix::io::Errno;
    use rustix::process::{getpriority_process, setpriority_process};
    use rustix::thread::gettid;

    use super::{class_of_niceness, niceness_of, read_back_of_niceness};
    use crate::class::{ClassMechanism, ClassRefusal, ClassReport, ReadBack, ThreadClass};
    use crate::error::TopologyError;

    /// The niceness of the calling thread, as a mechanism.
    fn mechanism(niceness: i32) -> ClassMechanism {
        ClassMechanism::Niceness(i8::try_from(niceness).unwrap_or(i8::MAX))
    }

    /// Poses `class` on the calling thread by its niceness, then reads it back: a niceness
    /// the system refuses (no right to lower it) leaves the thread at its own, said by the
    /// read back.
    pub(crate) fn pose(class: ThreadClass) -> Result<ClassReport, TopologyError> {
        let refused = |refusal| TopologyError::ClassRefused { class, refusal };
        let Some(niceness) = niceness_of(class) else {
            return Err(refused(ClassRefusal::UnavailableOnPlatform));
        };
        let thread = gettid();
        if let Err(error) = setpriority_process(Some(thread), niceness)
            && error != Errno::ACCESS
            && error != Errno::PERM
        {
            return Err(refused(ClassRefusal::SystemFailed));
        }
        let Ok(read) = getpriority_process(Some(thread)) else {
            return Err(refused(ClassRefusal::SystemFailed));
        };
        let read_back = if read == niceness {
            ReadBack::Exact(class)
        } else {
            ReadBack::Differs(class_of_niceness(read))
        };
        Ok(ClassReport {
            requested: class,
            read_back,
            mechanism: mechanism(read),
        })
    }

    /// The class of the calling thread, by its niceness.
    pub(crate) fn current() -> ReadBack {
        match getpriority_process(Some(gettid())) {
            Ok(niceness) => read_back_of_niceness(niceness),
            Err(_) => ReadBack::NotReadable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_class_has_its_niceness_and_reads_back_to_itself() {
        for class in ThreadClass::ALL {
            match niceness_of(class) {
                Some(niceness) => assert_eq!(class_of_niceness(niceness), class),
                None => assert_eq!(class, ThreadClass::RealtimeAudio),
            }
        }
        // Between two classes, the lower one.
        assert_eq!(class_of_niceness(-5), ThreadClass::Prompt);
        assert_eq!(class_of_niceness(3), ThreadClass::Standard);
        assert_eq!(class_of_niceness(15), ThreadClass::Idle);
        // Read back exact only at the niceness of a class.
        use crate::class::ReadBack;
        assert_eq!(
            read_back_of_niceness(5),
            ReadBack::Exact(ThreadClass::Standard)
        );
        assert_eq!(
            read_back_of_niceness(3),
            ReadBack::Differs(ThreadClass::Standard)
        );
        assert_eq!(
            read_back_of_niceness(-5),
            ReadBack::Differs(ThreadClass::Prompt)
        );
    }
}
