//! The memory pressure source of the system's queues, created once, and the level it posts.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use dispatch2::{
    _dispatch_source_type_memorypressure, DispatchObject, DispatchRetained, DispatchSource,
    dispatch_function_t, dispatch_source_memorypressure_flags_t, dispatch_source_type_t,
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
const NOTHING_POSTED: u32 = 0;
/// Fixed (format): the held value of [`SystemPressure::Normal`].
const HELD_NORMAL: u32 = 1;
/// Fixed (format): the held value of [`SystemPressure::Warning`].
const HELD_WARNING: u32 = 2;
/// Fixed (format): the held value of [`SystemPressure::Critical`].
const HELD_CRITICAL: u32 = 3;
/// Fixed (format): the bits of the level in the word.
const LEVEL_BITS: u32 = 0b11;
/// Fixed (format): the bit of the word that marks a level to read again: an event came whose
/// flags did not tell the level.
const TO_READ_AGAIN: u32 = 0b100;
/// Fixed (format): the level and its mark, what tells the reader whether to read the key.
const LEVEL_AND_MARK: u32 = LEVEL_BITS | TO_READ_AGAIN;
/// Fixed (format): the bit of the word that says the tests hold the level: set only by
/// [`deliver_for_test`], under the two barriers of the test aids; while it is set, the handler
/// writes nothing, so that no real event of the machine changes a level a test posted. In a
/// build without the test aids it is never set, and its check is one AND.
const TESTS_HOLD: u32 = 0b1000;
/// Fixed (format): the shift of the generation in the word, above the level and its mark.
const GENERATION_SHIFT: u32 = 8;
/// Fixed (format): one step of the generation in the word; it wraps after 2^24 events, far
/// more than can come between a load and its compare-and-set.
const ONE_GENERATION: u32 = 1 << GENERATION_SHIFT;
/// Fixed (format): the bits of the word below its generation: the level, its mark and the bit
/// of the tests.
const STATE_BITS: u32 = ONE_GENERATION - 1;

impl SystemPressure {
    /// The value held for the level.
    const fn held(self) -> u32 {
        match self {
            Self::Normal => HELD_NORMAL,
            Self::Warning => HELD_WARNING,
            Self::Critical => HELD_CRITICAL,
        }
    }

    /// The level of a word; `None` when nothing was posted.
    const fn of_word(word: u32) -> Option<Self> {
        match word & LEVEL_BITS {
            HELD_NORMAL => Some(Self::Normal),
            HELD_WARNING => Some(Self::Warning),
            HELD_CRITICAL => Some(Self::Critical),
            _ => None,
        }
    }

    /// The level of the flags of an event when exactly one of the three is set. The queue
    /// merges the flags of the events it holds while the handler runs: after a rise then a
    /// fall, `CRITICAL | NORMAL`, which says neither the order nor the level now; such an event
    /// gives `None`, as does one with no flag. A single flag is the level now: every event the
    /// queue merged into it was of that level.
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

/// What the signal holds now, its whole word taken in one load: the level, whether it is to be
/// read again, and the generation. Given back to [`settle`], which changes it only if no event
/// came since.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Posted {
    /// The word.
    word: u32,
}

impl Posted {
    /// The level held; `None` when nothing was posted.
    pub const fn level(self) -> Option<SystemPressure> {
        SystemPressure::of_word(self.word)
    }

    /// Whether the reader must read the key to know the level: nothing posted, a level to read
    /// again, or a level other than normal (an event the system never sent would freeze it; at
    /// normal, the system tells a rise).
    pub const fn to_read(self) -> bool {
        self.word & LEVEL_AND_MARK != HELD_NORMAL
    }

    /// `level`, marked to read again or not, at the first generation, for the tests of the
    /// readers.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub const fn for_test(level: Option<SystemPressure>, to_read_again: bool) -> Self {
        let held = match level {
            Some(level) => level.held(),
            None => NOTHING_POSTED,
        };
        Self {
            word: if to_read_again {
                held | TO_READ_AGAIN
            } else {
                held
            },
        }
    }
}

/// The word the signal holds, `NOTHING_POSTED` before the first event or reading: the level in
/// its low bits, the mark of a level to read again, the bit of the tests (`TESTS_HOLD`, never
/// set outside the test aids), and above them a generation every event of
/// the source increments, so that one compare-and-set on the whole word tells any event since a
/// load, even one that put back the same level. Relaxed everywhere: a value read alone, which
/// orders nothing else; the reader changes it only by a compare-and-set on the whole word.
static WORD: AtomicU32 = AtomicU32::new(NOTHING_POSTED);

/// The source, created once per process, activated and kept for its whole life; `None` when it
/// could not be created.
static SOURCE: OnceLock<Option<DispatchRetained<DispatchSource>>> = OnceLock::new();

/// Arms the signal: creates the source on the first call and activates it, so that each later
/// event reaches [`posted`]. Whether the signal is armed; later calls cost one load.
pub fn arm() -> bool {
    let mut created = false;
    let source = SOURCE.get_or_init(|| {
        created = true;
        create(on_pressure_event)
    });
    if created && let Some(source) = source {
        // Activated once it is in `SOURCE`.
        source.activate();
    }
    source.is_some()
}

/// What the signal holds now. One atomic load: no allocation, no call to the system.
pub fn posted() -> Posted {
    Posted {
        word: WORD.load(Ordering::Relaxed),
    }
}

/// Sets the level to what the reader read from the key, `read`, its mark cleared, or, when the
/// key could not be read (`None`), marks the level held to be read again; only if the word is
/// still `seen`: an event that came meanwhile, even of the same level, changed the generation,
/// and is kept. Whether it was set.
pub fn settle(seen: Posted, read: Option<SystemPressure>) -> bool {
    settle_in(&WORD, seen, read)
}

/// [`settle`] on `word`; the bit of the tests is kept as it is.
fn settle_in(word: &AtomicU32, seen: Posted, read: Option<SystemPressure>) -> bool {
    let kept = seen.word & !(STATE_BITS & !TESTS_HOLD);
    let new = read.map_or(seen.word | TO_READ_AGAIN, |level| kept | level.held());
    word.compare_exchange(seen.word, new, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
}

/// Posts `level` as an event of a single flag does, for the tests of the readers of the level,
/// and sets the bit of the tests in the same update: from then on, the handler writes nothing.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub fn deliver_for_test(level: SystemPressure) {
    let _previous = WORD.try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
        Some(after_event(held, Some(level)) | TESTS_HOLD)
    });
}

/// The source of the memory pressure events, inactive, its handler `handler` set: the handler
/// that writes the word is given to the source of [`arm`] alone, so that it reads the flags of
/// that source only. `None` only when the
/// mask of the three levels does not fit the system's word (it always does on these systems):
/// that is the one case the reader's fallback to the key covers. Were the system to give back
/// NULL, `dispatch2` would panic; it does not with these arguments (the `// SAFETY:` below).
fn create(handler: dispatch_function_t) -> Option<DispatchRetained<DispatchSource>> {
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
    // The source is created inactive and its handler is set before it is activated, as the
    // system asks; and a source must be activated before it is released: `arm` activates its
    // source at once and keeps it for the whole process (it lives in a `static`), and the test
    // that makes a source of its own activates it before cancelling and releasing it.
    let source = unsafe { DispatchSource::new(kind, 0, mask, None) };
    source.set_event_handler_f(handler);
    Some(source)
}

/// The handler of the source of [`arm`], which the system calls on a thread of its own at each
/// event, outside any frame. It reads nothing of the system and allocates nothing: the flags of
/// the event, one atomic update. No lock, nothing that can unwind.
extern "C" fn on_pressure_event(_context: *mut c_void) {
    let Some(Some(source)) = SOURCE.get() else {
        return;
    };
    take_level(&WORD, SystemPressure::of_one_flag(source.data()));
}

/// Takes an event into `word`, its generation incremented: the level of its single flag, its
/// mark cleared (`Some`); else (`None`, merged flags) the level held kept and marked to read
/// again, which the reader settles at its next pass from the key. Nothing is written while the
/// bit of the tests is set: the check and the write are one update.
fn take_level(word: &AtomicU32, level: Option<SystemPressure>) {
    let _previous = word.try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
        (held & TESTS_HOLD == 0).then(|| after_event(held, level))
    });
}

/// The word after an event on `held`: its generation incremented; the level of the event, its
/// mark cleared (`Some`), or the level held, marked (`None`); the bit of the tests kept.
const fn after_event(held: u32, level: Option<SystemPressure>) -> u32 {
    let kept = (held & !STATE_BITS).wrapping_add(ONE_GENERATION) | (held & TESTS_HOLD);
    match level {
        Some(level) => kept | level.held(),
        None => kept | (held & LEVEL_BITS) | TO_READ_AGAIN,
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

    /// What `word` holds.
    fn held(word: &AtomicU32) -> Posted {
        Posted {
            word: word.load(Ordering::Relaxed),
        }
    }

    #[test]
    fn one_flag_gives_its_level_and_merged_flags_mark_the_level() {
        let (normal, warn, critical) = bits();
        let word = AtomicU32::new(HELD_NORMAL);
        take_level(&word, SystemPressure::of_one_flag(warn));
        assert_eq!(held(&word).level(), Some(SystemPressure::Warning));
        assert!(held(&word).to_read());
        // A rise then a fall, merged by the queue: the level kept, marked to read again.
        take_level(&word, SystemPressure::of_one_flag(critical | normal));
        assert_eq!(held(&word).level(), Some(SystemPressure::Warning));
        assert_ne!(held(&word).word & TO_READ_AGAIN, 0);
        // The reader settles it from the key: normal, its mark cleared.
        assert!(settle_in(&word, held(&word), Some(SystemPressure::Normal)));
        assert_eq!(held(&word).level(), Some(SystemPressure::Normal));
        assert!(!held(&word).to_read());
        // Each event incremented the generation; the reader's settling did not.
        assert_eq!(held(&word).word >> GENERATION_SHIFT, 2);
        assert_eq!(SystemPressure::of_one_flag(0), None);
        assert_eq!(SystemPressure::of_one_flag(warn | critical), None);
        assert_eq!(
            SystemPressure::of_one_flag(critical),
            Some(SystemPressure::Critical)
        );
    }

    #[test]
    fn an_event_of_the_same_level_makes_settle_fail() {
        let word = AtomicU32::new(HELD_CRITICAL);
        let seen = held(&word);
        assert!(seen.to_read());
        // An event of the same level comes between the load and the reading of the key.
        take_level(&word, Some(SystemPressure::Critical));
        assert_eq!(held(&word).level(), seen.level());
        assert!(!settle_in(&word, seen, Some(SystemPressure::Normal)));
        assert_eq!(held(&word).level(), Some(SystemPressure::Critical));
        // Any other event, too.
        let seen = held(&word);
        take_level(&word, Some(SystemPressure::Warning));
        assert!(!settle_in(&word, seen, Some(SystemPressure::Normal)));
        assert_eq!(held(&word).level(), Some(SystemPressure::Warning));
        // A key unreadable at arming: nothing posted, then marked to read again.
        let empty = AtomicU32::new(NOTHING_POSTED);
        assert!(settle_in(&empty, Posted::for_test(None, false), None));
        assert_eq!(empty.load(Ordering::Relaxed), TO_READ_AGAIN);
        assert!(held(&empty).to_read());
        for level in [
            SystemPressure::Normal,
            SystemPressure::Warning,
            SystemPressure::Critical,
        ] {
            assert_eq!(Posted::for_test(Some(level), false).level(), Some(level));
        }
    }

    #[test]
    fn while_the_tests_hold_the_level_an_event_writes_nothing() {
        let word = AtomicU32::new(HELD_CRITICAL | TESTS_HOLD);
        let before = held(&word);
        // A real event of the machine, read in the same update as the bit: nothing written.
        take_level(&word, Some(SystemPressure::Normal));
        assert_eq!(held(&word), before);
        // The reader still reads the key under pressure, and its settling keeps the bit.
        assert!(before.to_read());
        assert!(settle_in(&word, before, Some(SystemPressure::Normal)));
        assert_eq!(held(&word).word & TESTS_HOLD, TESTS_HOLD);
        // At normal, held by the tests, the key is not read.
        assert!(!held(&word).to_read());
        // A test's own post keeps the bit and counts as an event.
        assert_eq!(
            after_event(HELD_NORMAL | TESTS_HOLD, Some(SystemPressure::Warning)),
            ONE_GENERATION | HELD_WARNING | TESTS_HOLD
        );
    }

    /// A handler that writes nothing, for a source of a test's own.
    extern "C" fn ignore_event(_context: *mut c_void) {}

    #[test]
    fn a_source_of_its_own_activates() {
        // A source of this test alone, activated without anything posted: the system takes it.
        let source = create(ignore_event);
        assert!(source.is_some());
        if let Some(source) = source {
            source.activate();
            assert_eq!(source.testcancel(), 0);
            source.cancel();
            assert_ne!(source.testcancel(), 0);
        }
        assert!(arm());
        assert!(arm());
    }
}
