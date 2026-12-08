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

/// Fixed (format): the level held when nothing was posted yet.
const NOTHING_POSTED: u8 = 0;
/// Fixed (format): the held value of [`SystemPressure::Normal`].
const HELD_NORMAL: u8 = 1;
/// Fixed (format): the held value of [`SystemPressure::Warning`].
const HELD_WARNING: u8 = 2;
/// Fixed (format): the held value of [`SystemPressure::Critical`].
const HELD_CRITICAL: u8 = 3;
/// Fixed (format): the bit of the held value that marks a level to read again: an event came
/// whose level neither the key nor its flags told. Kept in the same atomic as the level, so
/// that one compare-and-set settles both.
const TO_READ_AGAIN: u8 = 0x80;

/// What a reader of the level asks the key when the source posts an event: the kernel's level
/// now, `None` when the key cannot be read. Given by the reader at [`arm`]; called on the
/// system's thread, it must neither lock nor panic.
pub type ReadKey = fn() -> Option<SystemPressure>;

impl SystemPressure {
    /// The value held for the level.
    const fn held(self) -> u8 {
        match self {
            Self::Normal => HELD_NORMAL,
            Self::Warning => HELD_WARNING,
            Self::Critical => HELD_CRITICAL,
        }
    }

    /// The level of a held value, its mark of a level to read again left out; `None` when
    /// nothing was posted.
    const fn of_held(held: u8) -> Option<Self> {
        match held & !TO_READ_AGAIN {
            HELD_NORMAL => Some(Self::Normal),
            HELD_WARNING => Some(Self::Warning),
            HELD_CRITICAL => Some(Self::Critical),
            _ => None,
        }
    }

    /// The level of the flags of an event when exactly one of the three is set. The queue
    /// merges the flags of the events it holds while the handler runs: after a rise then a
    /// fall, `CRITICAL | NORMAL`, which says neither the order nor the level now; such an event
    /// gives `None`, as does one with no flag.
    fn of_one_flag(flags: usize) -> Option<Self> {
        let mut set = LEVEL_FLAGS
            .into_iter()
            .filter(|&(flag, _)| bit_of(flag).is_some_and(|bit| flags & bit != 0));
        match (set.next(), set.next()) {
            (Some((_, level)), None) => Some(level),
            _ => None,
        }
    }
}

/// Fixed (format): the flag of each of the three levels the system defines for the events of
/// the source, strongest first.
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

/// What the signal holds now, taken in one load: the level, and whether it is to be read again.
/// Given back to [`settle`], which changes it only if nothing was posted since.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Posted {
    /// The held value.
    held: u8,
}

impl Posted {
    /// The level held; `None` when nothing was posted.
    pub const fn level(self) -> Option<SystemPressure> {
        SystemPressure::of_held(self.held)
    }

    /// Whether the reader must read the key to know the level: nothing posted, a level to read
    /// again, or a level other than normal (an event the system never sent would freeze it;
    /// at normal, the system tells a rise).
    pub const fn to_read(self) -> bool {
        self.held != HELD_NORMAL
    }

    /// `level`, marked to read again or not, for the tests of the readers.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub const fn for_test(level: Option<SystemPressure>, to_read_again: bool) -> Self {
        let held = match level {
            Some(level) => level.held(),
            None => NOTHING_POSTED,
        };
        Self {
            held: if to_read_again {
                held | TO_READ_AGAIN
            } else {
                held
            },
        }
    }
}

/// The level the signal holds and its mark, `NOTHING_POSTED` before the first. Relaxed
/// everywhere: a value read alone, which orders nothing else; its changes by the reader go
/// through a compare-and-set.
static LEVEL: AtomicU8 = AtomicU8::new(NOTHING_POSTED);

/// What the handler finds: the source, created once per process and kept for its whole life,
/// and the reader's reading of the key.
struct Armed {
    /// The source.
    source: DispatchRetained<DispatchSource>,
    /// The reading of the key at each event.
    read_key: ReadKey,
}

/// The source and the reading of the key; `None` when the source could not be created.
static ARMED: OnceLock<Option<Armed>> = OnceLock::new();

/// Fixed (test): whether [`arm`] activates the source it creates. Not in the tests, nor in a
/// build that opens the test aids: there [`deliver_for_test`] is the only writer of the level,
/// and no real event of the machine can change a level a test posted.
const ACTIVATES: bool = !cfg!(any(test, all(feature = "test-support", debug_assertions)));

/// Arms the signal: creates the source on the first call, with `read_key` as the reading of the
/// key at each event, and activates it, so that each later change of level reaches [`posted`].
/// Whether the signal is armed; later calls cost one load, and their `read_key` is not taken.
pub fn arm(read_key: ReadKey) -> bool {
    let mut created = false;
    let armed = ARMED.get_or_init(|| {
        created = true;
        create().map(|source| Armed { source, read_key })
    });
    if created
        && ACTIVATES
        && let Some(armed) = armed
    {
        // Activated once it is in `ARMED`, where the handler finds it.
        armed.source.activate();
    }
    armed.is_some()
}

/// What the signal holds now. One atomic load: no allocation, no call to the system.
pub fn posted() -> Posted {
    Posted {
        held: LEVEL.load(Ordering::Relaxed),
    }
}

/// Sets the level to what the reader read from the key, `read`, or, when the key could not be
/// read (`None`), marks the level held to be read again; only if the signal still holds
/// `seen`: an event posted meanwhile is newer than the reading, and is kept. Whether it was
/// set.
pub fn settle(seen: Posted, read: Option<SystemPressure>) -> bool {
    settle_in(&LEVEL, seen, read)
}

/// [`settle`] on `level`.
fn settle_in(level: &AtomicU8, seen: Posted, read: Option<SystemPressure>) -> bool {
    let new = read.map_or(seen.held | TO_READ_AGAIN, SystemPressure::held);
    level
        .compare_exchange(seen.held, new, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
}

/// Posts `level` as the system's handler does when it reads it, for the tests of the readers of
/// the level.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn deliver_for_test(level: SystemPressure) {
    LEVEL.store(level.held(), Ordering::Relaxed);
}

/// The source of the memory pressure events, inactive, its handler set. `None` only when the
/// mask of the three levels does not fit the system's word (it always does on these systems):
/// that is the one case the reader's fallback to the key covers. Were the system to give back
/// NULL, `dispatch2` would panic; it does not with these arguments (the `// SAFETY:` below).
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
    // never released (it lives in a `static`): a source the system never disposes of needs no
    // activation before it goes, which spares the tests theirs (`ACTIVATES`).
    let source = unsafe { DispatchSource::new(kind, 0, mask, None) };
    source.set_event_handler_f(on_pressure_event);
    Some(source)
}

/// The handler the system calls on a thread of its own at each event, outside any frame;
/// events are rare. No lock, nothing that can unwind.
extern "C" fn on_pressure_event(_context: *mut c_void) {
    let Some(Some(armed)) = ARMED.get() else {
        return;
    };
    take_event(&LEVEL, armed.source.data(), armed.read_key);
}

/// Takes an event of flags `flags` into `level`: the key read again, as the flags merged by the
/// queue may not say the level now; when it cannot be read, the flag alone if only one is set;
/// else the level held is kept and marked to read again, which the reader settles at its next
/// pass.
fn take_event(level: &AtomicU8, flags: usize, read_key: ReadKey) {
    match read_key().or_else(|| SystemPressure::of_one_flag(flags)) {
        Some(read) => level.store(read.held(), Ordering::Relaxed),
        None => {
            level.fetch_or(TO_READ_AGAIN, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bits of the three flags: normal, warning, critical.
    fn bits() -> (usize, usize, usize) {
        let bit = |flag| bit_of(flag).unwrap_or(0);
        (
            bit(dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_NORMAL),
            bit(dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_WARN),
            bit(dispatch_source_memorypressure_flags_t::DISPATCH_MEMORYPRESSURE_CRITICAL),
        )
    }

    fn key_normal() -> Option<SystemPressure> {
        Some(SystemPressure::Normal)
    }

    fn key_unreadable() -> Option<SystemPressure> {
        None
    }

    #[test]
    fn merged_flags_take_the_level_of_the_key() {
        let (normal, warn, critical) = bits();
        // A rise then a fall, merged by the queue: the key says normal.
        let level = AtomicU8::new(HELD_WARNING);
        take_event(&level, critical | normal, key_normal);
        assert_eq!(
            SystemPressure::of_held(level.load(Ordering::Relaxed)),
            Some(SystemPressure::Normal)
        );
        // The key unreadable: one flag alone gives its level.
        take_event(&level, warn, key_unreadable);
        assert_eq!(level.load(Ordering::Relaxed), HELD_WARNING);
        // The key unreadable and the flags merged: the level kept, marked to read again.
        take_event(&level, critical | normal, key_unreadable);
        assert_eq!(level.load(Ordering::Relaxed), HELD_WARNING | TO_READ_AGAIN);
        let marked = Posted {
            held: level.load(Ordering::Relaxed),
        };
        assert_eq!(marked.level(), Some(SystemPressure::Warning));
        assert!(marked.to_read());
        assert_eq!(SystemPressure::of_one_flag(0), None);
        assert_eq!(SystemPressure::of_one_flag(warn | critical), None);
        assert_eq!(
            SystemPressure::of_one_flag(critical),
            Some(SystemPressure::Critical)
        );
    }

    #[test]
    fn a_settled_level_gives_way_to_a_newer_event() {
        let level = AtomicU8::new(HELD_CRITICAL);
        let seen = Posted {
            held: level.load(Ordering::Relaxed),
        };
        assert!(seen.to_read());
        // An event comes between the load and the reading of the key: it stays.
        level.store(HELD_WARNING, Ordering::Relaxed);
        assert!(!settle_in(&level, seen, Some(SystemPressure::Normal)));
        assert_eq!(level.load(Ordering::Relaxed), HELD_WARNING);
        // Nothing came: the reading settles it, its mark cleared.
        let seen = Posted {
            held: HELD_WARNING | TO_READ_AGAIN,
        };
        level.store(seen.held, Ordering::Relaxed);
        assert!(settle_in(&level, seen, Some(SystemPressure::Normal)));
        let now = Posted {
            held: level.load(Ordering::Relaxed),
        };
        assert_eq!(now.level(), Some(SystemPressure::Normal));
        assert!(!now.to_read());
        // A key unreadable at arming: nothing posted, then marked to read again.
        let empty = AtomicU8::new(NOTHING_POSTED);
        assert!(settle_in(&empty, Posted::for_test(None, false), None));
        assert_eq!(empty.load(Ordering::Relaxed), TO_READ_AGAIN);
        assert!(
            Posted {
                held: TO_READ_AGAIN
            }
            .to_read()
        );
    }

    #[test]
    fn the_signal_arms_once_without_activating_in_the_tests() {
        const { assert!(!ACTIVATES) };
        assert!(arm(key_normal));
        assert!(arm(key_unreadable));
        assert!(ARMED.get().is_some_and(Option::is_some));
        for level in [
            SystemPressure::Normal,
            SystemPressure::Warning,
            SystemPressure::Critical,
        ] {
            assert_eq!(SystemPressure::of_held(level.held()), Some(level));
            assert_eq!(Posted::for_test(Some(level), false).level(), Some(level));
        }
    }
}
