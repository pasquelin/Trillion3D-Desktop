//! The memory pressure source of the system's queues, created once, and the level it posts.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use dispatch2::{
    _dispatch_source_type_memorypressure, DispatchObject, DispatchRetained, DispatchSource,
    dispatch_source_memorypressure_flags_t, dispatch_source_type_t,
};

/// A memory pressure level the system posts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SystemPressure {
    /// The memory is enough.
    Normal,
    /// The system asks the programs to give memory back.
    Warning,
    /// The system is about to stop programs to get memory back.
    Critical,
}

/// Fixed (format): the level held when the system has posted none yet.
const NOTHING_POSTED: u8 = 0;
/// Fixed (format): the held value of [`SystemPressure::Normal`].
const HELD_NORMAL: u8 = 1;
/// Fixed (format): the held value of [`SystemPressure::Warning`].
const HELD_WARNING: u8 = 2;
/// Fixed (format): the held value of [`SystemPressure::Critical`].
const HELD_CRITICAL: u8 = 3;

impl SystemPressure {
    /// The value held for the level.
    const fn held(self) -> u8 {
        match self {
            Self::Normal => HELD_NORMAL,
            Self::Warning => HELD_WARNING,
            Self::Critical => HELD_CRITICAL,
        }
    }

    /// The level of a held value; `None` when nothing was posted.
    const fn of_held(held: u8) -> Option<Self> {
        match held {
            HELD_NORMAL => Some(Self::Normal),
            HELD_WARNING => Some(Self::Warning),
            HELD_CRITICAL => Some(Self::Critical),
            _ => None,
        }
    }

    /// The level of the flags of an event of the source, the strongest when several are set
    /// (events coalesce while the handler runs); `None` when none of the three is set.
    fn of_flags(flags: usize) -> Option<Self> {
        LEVEL_FLAGS
            .into_iter()
            .find(|&(flag, _)| bit_of(flag).is_some_and(|bit| flags & bit != 0))
            .map(|(_, level)| level)
    }
}

/// The flag of each level in the events of the source, strongest first.
const LEVEL_FLAGS: [(dispatch_source_memorypressure_flags_t, SystemPressure); 3] = [
    (
        dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_CRITICAL,
        SystemPressure::Critical,
    ),
    (
        dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_WARN,
        SystemPressure::Warning,
    ),
    (
        dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_NORMAL,
        SystemPressure::Normal,
    ),
];

/// The bit of a flag in the system's word; `None` when it does not fit (it always does on
/// these systems).
fn bit_of(flag: dispatch_source_memorypressure_flags_t) -> Option<usize> {
    usize::try_from(flag.0).ok()
}

/// The last level the system posted, `NOTHING_POSTED` before the first. Relaxed everywhere: a
/// value read alone, which orders nothing else.
static LEVEL: AtomicU8 = AtomicU8::new(NOTHING_POSTED);

/// The source, created and activated once per process and kept for its whole life; `None`
/// when it could not be created.
static SOURCE: OnceLock<Option<DispatchRetained<DispatchSource>>> = OnceLock::new();

/// Arms the signal: creates the source on the first call and activates it, so that each later
/// change of level reaches [`latest`]. Whether the signal is armed; later calls cost one load.
pub fn arm() -> bool {
    let mut created = false;
    let source = SOURCE.get_or_init(|| {
        created = true;
        create()
    });
    if created && let Some(source) = source {
        // Activated once it is in `SOURCE`, where the handler finds it.
        source.activate();
    }
    source.is_some()
}

/// The last level the system posted since [`arm`]; `None` until the first change, or when the
/// signal is not armed. One atomic load: no allocation, no call to the system.
pub fn latest() -> Option<SystemPressure> {
    SystemPressure::of_held(LEVEL.load(Ordering::Relaxed))
}

/// Posts `level` as the system's handler does, for the tests of the readers of the level.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn deliver_for_test(level: SystemPressure) {
    LEVEL.store(level.held(), Ordering::Relaxed);
}

/// The source of the memory pressure events, inactive, its handler set; `None` when the mask
/// of the three levels does not fit the system's word (it always does on these systems).
fn create() -> Option<DispatchRetained<DispatchSource>> {
    let mask = LEVEL_FLAGS
        .into_iter()
        .try_fold(0_usize, |mask, (flag, _)| {
            bit_of(flag).map(|bit| mask | bit)
        })?;
    let kind: dispatch_source_type_t = (&raw const _dispatch_source_type_memorypressure).cast_mut();
    // SAFETY: `dispatch_source_create`'s preconditions, as its documentation writes them:
    // (1) the type is one of the system's source types: the address of the system's own
    // memory pressure type, taken from its symbol, never written through; (2) the handle is
    // the one this type reads, none (0, "n/a" for this type in the documentation); (3) the
    // mask holds only the flags of this type, the three levels the system defines for it;
    // (4) no queue: the source then runs its handler on the default global queue. With valid
    // arguments the system never gives back NULL, so the wrapper's check for it never fires.
    // The source is created inactive, its handler is set before it is activated, and it is
    // activated once and never released (it lives in a `static`), as the system asks of a
    // source before it is disposed of.
    let source = unsafe { DispatchSource::new(kind, 0, mask, None) };
    source.set_event_handler_f(on_pressure_event);
    Some(source)
}

/// The handler the system calls on a thread of its own at each change of level: the level of
/// the event, put in `LEVEL`. No allocation, no lock, nothing that can unwind.
extern "C" fn on_pressure_event(_context: *mut c_void) {
    let Some(Some(source)) = SOURCE.get() else {
        return;
    };
    if let Some(level) = SystemPressure::of_flags(source.data()) {
        LEVEL.store(level.held(), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strongest_flag_of_an_event_is_its_level() {
        let bit = |flag| bit_of(flag).unwrap_or(0);
        let normal = bit(dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_NORMAL);
        let warn = bit(dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_WARN);
        let critical =
            bit(dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_CRITICAL);
        assert_eq!(
            SystemPressure::of_flags(normal),
            Some(SystemPressure::Normal)
        );
        assert_eq!(
            SystemPressure::of_flags(warn),
            Some(SystemPressure::Warning)
        );
        assert_eq!(
            SystemPressure::of_flags(normal | warn | critical),
            Some(SystemPressure::Critical)
        );
        assert_eq!(SystemPressure::of_flags(0), None);
        for level in [
            SystemPressure::Normal,
            SystemPressure::Warning,
            SystemPressure::Critical,
        ] {
            assert_eq!(SystemPressure::of_held(level.held()), Some(level));
        }
        assert_eq!(SystemPressure::of_held(NOTHING_POSTED), None);
    }

    #[test]
    fn the_signal_arms_once_and_a_posted_level_is_read() {
        assert!(arm());
        assert!(arm());
        assert!(SOURCE.get().is_some_and(Option::is_some));
        deliver_for_test(SystemPressure::Warning);
        assert_eq!(latest(), Some(SystemPressure::Warning));
        deliver_for_test(SystemPressure::Normal);
        assert_eq!(latest(), Some(SystemPressure::Normal));
    }
}
