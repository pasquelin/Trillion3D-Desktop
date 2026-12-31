//! The classes of threads (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md §3.4, §3.23 point 7): each role asks
//! the system for a class named by what it asks, never a priority of its own; the engine
//! poses it on the thread itself, first, then reads back what the system took.

use crate::error::TopologyError;

/// A class of thread, named by what it asks of the system. Posed through one level of
/// `gdt-cpus`, which the library translates for each system (§3.4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ThreadClass {
    /// Latency and throughput at their best: the path of the frame.
    Critical,
    /// The user waits for the result.
    Prompt,
    /// No particular intent.
    Standard,
    /// Throughput that saves energy: service, entry point, background work — but under Windows,
    /// where the scheduler gives their threads `Prompt` by default.
    Economy,
    /// Work nobody waits for.
    Idle,
    /// A fixed priority, without decay: takes the thread out of the system's classes for
    /// good under macOS; never a default (DEC-108).
    FixedRealtime,
    /// A block of sound on time, always: the thread of the audio device. No safe way to pose
    /// it exists in this version: refused everywhere, and said (§3.23 point 7).
    RealtimeAudio,
}

t3dd_base::define_choice_table!(ThreadClass {
    Critical,
    Prompt,
    Standard,
    Economy,
    Idle,
    FixedRealtime,
    RealtimeAudio
} read byte);

impl ThreadClass {
    /// The name of the class, as the settings write it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Critical => "critical",
            Self::Prompt => "prompt",
            Self::Standard => "standard",
            Self::Economy => "economy",
            Self::Idle => "idle",
            Self::FixedRealtime => "fixed_realtime",
            Self::RealtimeAudio => "realtime_audio",
        }
    }

    /// The order of the classes of the system, from `Idle` (0) to `Critical` (4); the two
    /// classes outside the system's classes come above them. Not its rank (`rank`, the order
    /// its variants are written, what is stored of it). A `match` without a joker: a class
    /// added fails to build here (a test keeps it in accord with the table `BY_PRIORITY` of
    /// the tests).
    pub const fn priority(self) -> u8 {
        match self {
            Self::Idle => IDLE_PRIORITY,
            Self::Economy => ECONOMY_PRIORITY,
            Self::Standard => STANDARD_PRIORITY,
            Self::Prompt => PROMPT_PRIORITY,
            Self::Critical => CRITICAL_PRIORITY,
            Self::FixedRealtime => FIXED_REALTIME_PRIORITY,
            Self::RealtimeAudio => REALTIME_AUDIO_PRIORITY,
        }
    }
}

/// Fixed (structure): the priority of `Idle`, the lowest.
const IDLE_PRIORITY: u8 = 0;
/// Fixed (structure): the priority of `Economy`.
const ECONOMY_PRIORITY: u8 = 1;
/// Fixed (structure): the priority of `Standard`.
const STANDARD_PRIORITY: u8 = 2;
/// Fixed (structure): the priority of `Prompt`.
const PROMPT_PRIORITY: u8 = 3;
/// Fixed (structure): the priority of `Critical`, the highest class of the system.
const CRITICAL_PRIORITY: u8 = 4;
/// Fixed (structure): the priority of `FixedRealtime`, above the classes of the system.
const FIXED_REALTIME_PRIORITY: u8 = 5;
/// Fixed (structure): the priority of `RealtimeAudio`, the highest.
const REALTIME_AUDIO_PRIORITY: u8 = 6;

/// Fixed (structure): every class from the lowest to the highest, the order `priority` gives:
/// the five classes of the system from `Idle` to `Critical`, then the two outside them.
#[cfg(test)]
const BY_PRIORITY: [ThreadClass; ThreadClass::ALL.len()] = [
    ThreadClass::Idle,
    ThreadClass::Economy,
    ThreadClass::Standard,
    ThreadClass::Prompt,
    ThreadClass::Critical,
    ThreadClass::FixedRealtime,
    ThreadClass::RealtimeAudio,
];

/// What the read back of a class says.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReadBack {
    /// The class read is the one asked (for `current_thread_class`: the class read).
    Exact(ThreadClass),
    /// The system took another class: the thread is `refused`, and the engine goes on with
    /// what the system took.
    Differs(ThreadClass),
    /// Nothing reads the class back here.
    NotReadable,
}

/// The mechanism of the system a class landed on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClassMechanism {
    /// A quality of service class of the system (macOS); the relative offset within the
    /// class is not read back.
    QualityOfService,
    /// A fixed priority of a round-robin policy, at this value.
    FixedPriority(i8),
    /// A niceness (Linux), at this value.
    Niceness(i8),
    /// A priority of thread (Windows), at this value.
    ThreadPriority(i8),
    /// Another mechanism of the system, not named here.
    Other,
}

/// Why a class was not posed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClassRefusal {
    /// Nothing poses this class on this system in this version.
    UnavailableOnPlatform,
    /// The system refused it to this process.
    NotPermitted,
    /// The call to the system failed.
    SystemFailed,
    /// The system took a lower class than the one asked.
    TakenLower,
}

impl ClassRefusal {
    /// The reason, in words.
    pub const fn words(self) -> &'static str {
        match self {
            Self::UnavailableOnPlatform => "not available on this platform",
            Self::NotPermitted => "the system does not permit it to this process",
            Self::SystemFailed => "the call to the system failed",
            Self::TakenLower => "the system took a lower class than the one asked",
        }
    }

    /// The name of the reason, as `task.thread.list` gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::UnavailableOnPlatform => "unavailable_on_platform",
            Self::NotPermitted => "not_permitted",
            Self::SystemFailed => "system_failed",
            Self::TakenLower => "taken_lower",
        }
    }
}

/// What posing a class gave.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClassReport {
    /// The class asked.
    pub requested: ThreadClass,
    /// What the read back says.
    pub read_back: ReadBack,
    /// The mechanism it landed on.
    pub mechanism: ClassMechanism,
}

/// Poses `class` on the calling thread, then reads it back (§3.4: the system lets a class
/// be posed on the current thread only). Under macOS the read back is the class of the
/// thread read by the system when the request lands on a class of quality of service, what
/// `gdt-cpus` applied otherwise; under Linux and Windows, what `gdt-cpus` says was applied;
/// under Android, the niceness of the thread, posed and read by `rustix`. Refused under iOS,
/// iPadOS, tvOS, visionOS and watchOS (no safe interface: P7) and in the browser.
/// Off the frame: each thread does it first, then at its next rest when the class changes.
///
/// # Errors
///
/// `task.class_refused` when the class cannot be posed here (`RealtimeAudio` everywhere in
/// this version, every class where no library poses one) or the system refuses it outright.
/// A class the system takes lower comes back as `Ok` with `ReadBack::Differs`.
pub fn apply_class_to_current_thread(class: ThreadClass) -> Result<ClassReport, TopologyError> {
    crate::system::apply_class(class)
}

/// The class of the calling thread, read from the system: under the Apple systems, its
/// quality of service; under Android, its niceness; elsewhere `NotReadable`.
pub fn current_thread_class() -> ReadBack {
    crate::system::current_class()
}

/// Makes, on the calling thread, what the read back of its class keeps there, as its first pose
/// would: the same first read, once per thread (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` of the scheduler). A thread that
/// must have made what it keeps before a given moment — a worker, before it says it is
/// provisioned — calls it then; otherwise its first pose does it, before the class changes.
/// Off the frame.
pub fn ready_class_read_back() {
    crate::system::ready_class_read_back();
}

/// The second sign of a bridled process (§3.25 point 3): the class the main thread reads
/// at start, lower than `Critical` (the class the system gives the main thread), says the
/// process was started bridled (`utility` under a cap of class). Read on the Apple systems only
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md`
/// §3.25): elsewhere a class read back is no such sign (under Android, the main thread's niceness
/// of 0 reads below `Critical` on a free machine), and this gives `None`. `None` too when the class
/// cannot be read: the sign is missing, a limit said by `task.topology.get`.
pub fn main_thread_says_throttled(read_back: ReadBack) -> Option<bool> {
    main_thread_says_throttled_on(cfg!(target_vendor = "apple"), read_back)
}

/// The second sign where the system's classes say it (`apple`), or nowhere else.
pub(crate) fn main_thread_says_throttled_on(apple: bool, read_back: ReadBack) -> Option<bool> {
    if !apple {
        return None;
    }
    match read_back {
        ReadBack::Exact(class) | ReadBack::Differs(class) => {
            Some(class.priority() < ThreadClass::Critical.priority())
        }
        ReadBack::NotReadable => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_are_named_and_ordered() {
        let mut priorities: Vec<u8> = ThreadClass::ALL.iter().map(|c| c.priority()).collect();
        priorities.sort_unstable();
        priorities.dedup();
        assert_eq!(priorities.len(), ThreadClass::ALL.len());
        // The `match` of `priority` in accord with the order of the classes.
        for (at, class) in BY_PRIORITY.iter().enumerate() {
            assert_eq!(usize::from(class.priority()), at, "{class:?}");
        }
        // The priority is not the rank: each class keeps its priority, written out here, so
        // that the table written by rank never moves it.
        assert_eq!(
            ThreadClass::ALL.map(ThreadClass::priority),
            [4, 3, 2, 1, 0, 5, 6]
        );
        for class in ThreadClass::ALL {
            assert_eq!(ThreadClass::from_rank(class.rank()), Some(class));
        }
        assert_eq!(ThreadClass::Economy.name(), "economy");
        assert_eq!(ClassRefusal::NotPermitted.name(), "not_permitted");
        // The second sign of a bridle is read on the Apple systems only.
        let economy = ReadBack::Exact(ThreadClass::Economy);
        assert_eq!(main_thread_says_throttled_on(true, economy), Some(true));
        assert_eq!(main_thread_says_throttled_on(false, economy), None);
        assert_eq!(
            main_thread_says_throttled_on(true, ReadBack::Exact(ThreadClass::Critical)),
            Some(false)
        );
    }
}
