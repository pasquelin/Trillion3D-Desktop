//! The window of preparation (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): while a window is
//! open, the steps of the jobs declared « preparation » (`JobTraits::preparation`: indivisible,
//! not blocking — a creation of a pipeline, one call of the driver that cannot be cut) are taken
//! by the workers of service and by the helpers of preparation, a third sort of threads beside
//! the workers and the dedicated threads (§3.11 as the amendment adds to it). At the screen of
//! loading, where no track plays, the helpers take every hardware thread the process may use;
//! in play, the mode `task.preparation.in_play_mode` says how many, `off` by default on every
//! platform no bench measured: the image passes first.
//!
//! The window counts its openings by one atomic word: a second opening gives a second value,
//! the strictest kind of the two wins, and the window closes with the fall of its last value.
//! The width it publishes (`Scheduler::preparation_width`) is `min(s + H, M)`: `s` the workers
//! of service, `H` the helpers allowed now, `M` the bound of memory (`memory.rs`), which every
//! taker of a step of preparation passes, workers of service included. Closed, nothing is read
//! nor woken (D16): the helpers sleep on a wait of the system.

mod guard;
mod helpers;
mod memory;
mod priority;

use core::sync::atomic::{
    AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering, fence,
};
use std::sync::{Arc, Mutex, Weak};

use t3dd_alloc::{CacheAligned, MemoryPressure};
use t3dd_base::{NanoDuration, Nanos, PERMILLE};
use t3dd_reflect::Reflect;
use t3dd_topology::{CpuTopology, ThreadClass};

use crate::participant::{Count, Family, Shared};
use crate::queue::Shelf;
use crate::timer::TimerHandle;

pub(crate) use guard::GuardStatus;
pub(crate) use memory::EstimateSource;
pub(crate) use priority::InPlayPriority;

/// The kind of a window of preparation, as the one who opens it says it: one enumeration for
/// the window of loading of the modules and for the window of preparation of the scheduler.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "task.window_kind")]
pub enum WindowKind {
    /// No track of simulation plays: the screen of loading.
    #[default]
    LoadingScreen,
    /// A window opened while the game plays: a progressive loading.
    InPlay,
}

t3dd_base::define_choice_table!(WindowKind { LoadingScreen, InPlay } read byte);

impl WindowKind {
    /// Its word in an event and in an atomic word: its rank in `ALL`, the one numbering.
    pub const fn word(self) -> u64 {
        self.byte() as u64
    }

    /// Its name, as the arguments of the commands write it: the name its reflection gives,
    /// read of the one description of the type.
    pub const fn name(self) -> &'static str {
        <Self as t3dd_reflect::Reflected>::TYPE_DESC.variants[self.rank()].name
    }
}

/// How many helpers of preparation take steps in play (`task.preparation.in_play_mode`,
/// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (c)).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, Debug, Default, t3dd_settings::SettingChoice, Reflect,
)]
#[reflect(name = "task.preparation_in_play_mode_choice")]
#[setting_choice(table, read, byte)]
pub enum InPlayMode {
    /// No helper in play: the workers of service alone.
    #[default]
    Off,
    /// Only the hardware threads no worker of frame nor of service nor occupying thread holds.
    FreeThreads,
    /// Every hardware thread, at the lowest priority, the number set at each image by the
    /// guard of the image, which starts from zero.
    GuardedAll,
}

impl InPlayMode {
    /// Its name, as the settings write it: the name its reflection gives.
    pub const fn name(self) -> &'static str {
        <Self as t3dd_reflect::Reflected>::TYPE_DESC.variants[self.rank()].name
    }
}

/// Fixed (format): the name of the helpers of preparation, where a role or a family is written —
/// the profiler, `task.worker.list`, the journal of a panic: one name (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 4 M9).
pub(crate) const PREPARATION_NAME: &str = "preparation";

/// Fixed (structure): the sets of helpers, one per rule.
pub(crate) const HELPER_SETS: usize = HelperSet::ALL.len();

/// Fixed (math): the hardware threads from which the screen of loading has a helper at least: one
/// thread beside the worker of service.
const LEAST_THREADS_FOR_A_HELPER: u32 = 2;

/// The least helpers of the screen of loading on `hardware_threads`: one from two (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
/// point 4 (c)), none on one.
pub(crate) fn least_helpers(hardware_threads: u32) -> u32 {
    u32::from(hardware_threads >= LEAST_THREADS_FOR_A_HELPER)
}

/// The set of helpers a rule takes from: one for the screen of loading, one for play — a thread
/// never raises its priority (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (a)), so the two never share a thread.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HelperSet {
    /// The helpers of the screen of loading, at `task.preparation.helper_class`.
    LoadingScreen,
    /// The helpers of play, at `task.preparation.in_play_class`.
    InPlay,
}

// Both sets, in the order of their places: its rank is its place in every table kept per set.
t3dd_base::define_choice_table!(HelperSet {
    LoadingScreen,
    InPlay
});

impl HelperSet {
    /// Its name, as `task.thread.list` and `task.preparation.status` write it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::LoadingScreen => "loading_screen",
            Self::InPlay => "in_play",
        }
    }

    /// The letter its threads are named by (`t3dd-prep-l-0`, `t3dd-prep-p-0`): a name of a
    /// thread holds 15 bytes under Linux.
    pub(crate) const fn letter(self) -> char {
        match self {
            Self::LoadingScreen => 'l',
            Self::InPlay => 'p',
        }
    }
}

/// A stage the guard of the image reads against its own period (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 bis (a)).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GuardStage {
    /// The stage of output: from the start of its work to its delivery to the presentation,
    /// against the period of the image.
    Output,
    /// The step of the track of this number, against the period of its track.
    Track(u8),
}

impl GuardStage {
    /// Fixed (structure): the stages the guard tells apart: the output, then every track a
    /// number of eight bits names.
    pub(crate) const COUNT: usize = 1 + (u8::MAX as usize) + 1;

    /// Its place in the tables of the guard.
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Output => 0,
            Self::Track(track) => 1 + track as usize,
        }
    }
}

/// The guard of the image (`task.preparation.guard_*`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 bis).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GuardConfig {
    /// `task.preparation.guard_slack_us`, as a duration.
    pub slack: NanoDuration,
    /// `task.preparation.guard_baseline_images`.
    pub baseline_images: u32,
    /// `task.preparation.guard_blame_permille`.
    pub blame_permille: u32,
    /// `task.preparation.guard_memory_ms`, as a duration.
    pub memory: NanoDuration,
    /// `task.preparation.guard_fail_factor_permille`.
    pub fail_factor_permille: u32,
    /// `task.preparation.guard_climb_images`.
    pub climb_images: u32,
    /// `task.preparation.guard_climb_permille`.
    pub climb_permille: u32,
    /// `task.preparation.guard_load_change_permille`: how far the work of the output must move
    /// for the guard to read a change of the load.
    pub load_change_permille: u32,
}

/// The settings `task.preparation.*` the scheduler runs with (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PreparationConfig {
    /// `task.preparation.helpers`: the rule of the screen of loading, or the author's count.
    pub helpers: Count,
    /// `task.preparation.max_helpers`: `P`, or the author's ceiling.
    pub max_helpers: Count,
    /// `task.preparation.helper_class`; `None`: the class of the workers of service.
    pub helper_class: Option<ThreadClass>,
    /// `task.preparation.helper_stack_bytes`.
    pub helper_stack_bytes: usize,
    /// `task.preparation.creation_bytes`: the prudent cost of one creation.
    pub creation_bytes: u64,
    /// `task.preparation.creation_floor_bytes`: the least a measure brings it down to.
    pub creation_floor_bytes: u64,
    /// `task.preparation.measure_window`: the creations the measured peak is a p95 of.
    pub measure_window: u32,
    /// `task.preparation.measure_margin_permille`.
    pub measure_margin_permille: u32,
    /// `task.preparation.memory_sample_ms`, as a duration.
    pub memory_sample: NanoDuration,
    /// `task.preparation.memory_share_permille`.
    pub memory_share_permille: u32,
    /// `task.preparation.warning_share_permille`.
    pub warning_share_permille: u32,
    /// `task.preparation.in_play_mode`.
    pub in_play_mode: InPlayMode,
    /// Whether a source wrote `task.preparation.in_play_mode` — the project, the platform, the
    /// session —, rather than the default of the platform: what `task.preparation.status` says
    /// of its source (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 8).
    pub in_play_mode_written: bool,
    /// `task.preparation.in_play_share_permille`.
    pub in_play_share_permille: u32,
    /// `task.preparation.in_play_class`; `None`: the lowest priority the system lets pose.
    pub in_play_class: Option<ThreadClass>,
    /// The guard of the image.
    pub guard: GuardConfig,
    /// `task.preparation.linux_cgroup_idle`: whether a delegated group of control is used.
    pub linux_cgroup_idle: bool,
}

/// Fixed (structure): a count left to its rule, in the atomic word of a count.
const RULE: u32 = u32::MAX;

/// Fixed (structure): a class left to its rule, in the atomic word of a class.
const CLASS_RULE: u8 = u8::MAX;

/// The values of `task.preparation.*` that move while it runs, read without a lock.
struct Tunables {
    helpers: AtomicU32,
    max_helpers: AtomicU32,
    /// The class of each set, by its rank: `helper_class`, then `in_play_class`.
    classes: [AtomicU8; HELPER_SETS],
    stack_bytes: AtomicUsize,
    in_play_mode: AtomicU8,
    in_play_mode_written: AtomicBool,
    in_play_share: AtomicU32,
    memory_share: AtomicU32,
    warning_share: AtomicU32,
    cgroup_idle: AtomicBool,
}

/// A class, as its word holds it.
fn class_word(class: Option<ThreadClass>) -> u8 {
    class.map_or(CLASS_RULE, ThreadClass::byte)
}

/// A count, as its word holds it.
fn count_word(count: Count) -> u32 {
    match count {
        Count::Auto => RULE,
        Count::Set(value) => value,
    }
}

/// Fixed (structure): the bits of the openings in the word of the window, below its number.
const OPENING_BITS: u32 = u32::BITS;
/// Fixed (structure): the bit of the fact « a track plays », below the number of its window.
const TRACK_PLAYS: u64 = 1;
/// Fixed (structure): the bits below the number of the window in the word of the tracks.
const TRACK_BITS: u32 = 1;

/// The openings the word of the window holds.
fn window_openings(word: u64) -> u64 {
    word & ((1 << OPENING_BITS) - 1)
}

/// The number of the window the word of the window holds.
fn window_number(word: u64) -> u64 {
    word >> OPENING_BITS
}

/// What the window of preparation shares, made at start (`Shared::preparation`).
pub(crate) struct PreparationState {
    tunables: Tunables,
    /// The window in one word: its number — moved at each first opening, so that what a window
    /// learned (its tracks, its guard) never leaks into the next one —, then its openings
    /// (`window_number`, `window_openings`).
    window: AtomicU64,
    /// The openings of the kind `InPlay` among them: the strictest kind wins.
    in_play_openings: AtomicU32,
    /// When the window opened last, in nanoseconds of the clock of the scheduler.
    opened_at: AtomicU64,
    /// A track plays (`PreparationWindow::set_tracks_playing`): the number of the window that said
    /// it, then the fact in the low bit — a fact of a window closed since never counts.
    tracks_playing: AtomicU64,
    /// `P`: the hardware threads permitted to the process, bounded by its quota rounded down.
    hardware_threads: AtomicU32,
    /// The threads that occupy a core during the frame, read at the last application.
    occupying: AtomicU32,
    /// `H` of each set, as the last refresh wrote it.
    allowed: [CacheAligned<AtomicU32>; HELPER_SETS],
    /// The refreshes begun: a refresh that finds it moved after its writes computed on values
    /// another changed meanwhile, and computes again (`refresh`).
    refreshes: AtomicU64,
    /// The class of the workers of service the set of the screen of loading follows, as last
    /// applied: a change renews that set when it takes the class of the service.
    service_class: AtomicU8,
    /// `M`: the creations the memory admits at once.
    admitted_most: CacheAligned<AtomicU32>,
    /// The creations in flight: admitted, their step not ended.
    in_flight: CacheAligned<AtomicU32>,
    /// Those of them a helper runs: what the guard leaves out of its reference.
    helpers_in_flight: AtomicU32,
    /// The creations ended since the start.
    ended: AtomicU64,
    /// The steps taken by the helpers, and by the others (the workers of service, an attached
    /// thread).
    taken_by_helpers: AtomicU64,
    taken_by_others: AtomicU64,
    /// The bound of memory and its measure.
    pub(crate) memory: memory::MemoryBound,
    /// The guard of the image.
    pub(crate) guard: guard::Guard,
    /// The helpers of the two sets.
    pub(crate) sets: [helpers::HelperSetState; HELPER_SETS],
    /// The first place of the helpers among the participants: the loading set, then the set of
    /// play, `places_per_set` each.
    first_place: usize,
    places_per_set: usize,
    /// The priority the helpers of play took, and the group of control.
    pub(crate) in_play_priority: AtomicU8,
    pub(crate) cgroup: AtomicU8,
    /// The timer of the samples of memory, while a window is open: off the frame.
    sampler: Mutex<Option<TimerHandle>>,
    /// The scheduler's own shared state, weakly, for a task that makes threads (`BIRTH`).
    this: std::sync::OnceLock<Weak<Shared>>,
    /// What the close of a run of a frame band has to do, in one word, so that a close with
    /// nothing to do reads one word (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 3): `BIRTH_DUE`, a birth of the set of
    /// the rule asked and not posted yet (`ask_birth`); `SERVICE_DUE`, a step of preparation
    /// posted during a run that woke only a helper below the service (`wake_for_shelf`).
    due: AtomicU8,
    /// A `BIRTH` posted and not begun: the helpers of a renewed set that leave meanwhile post no
    /// other (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
    birth_posted: AtomicBool,
    /// Tests only: every post of `BIRTH` refused, as by a full reserve.
    #[cfg(test)]
    pub(crate) refuse_births: AtomicBool,
    /// Tests only: the helpers woken by `helpers::wake_one`.
    #[cfg(test)]
    pub(crate) helper_wakes: AtomicU32,
    /// Tests only: the posts of `BIRTH` tried.
    #[cfg(test)]
    pub(crate) births_posted: AtomicU32,
    /// Tests only: the threads a birth of helpers ran on.
    #[cfg(test)]
    pub(crate) born_on: Mutex<Vec<std::thread::ThreadId>>,
    /// Tests only: the next turn of a helper panics, out of any step (its frontier tried).
    #[cfg(test)]
    pub(crate) panic_next_turn: AtomicBool,
    /// Tests only: a close holds after its count fell while this is set, `held_in_close` saying
    /// it holds — an opening crossing it.
    #[cfg(test)]
    pub(crate) hold_in_close: AtomicBool,
    /// Tests only: a helper holds at its birth, before it looks whether it leaves, while this is
    /// set.
    #[cfg(test)]
    pub(crate) hold_at_birth: AtomicBool,
    /// Tests only: a helper woken holds, before it looks at the shelf, while this is set — a
    /// helper the system keeps off the cores.
    #[cfg(test)]
    pub(crate) hold_woken: AtomicBool,
    #[cfg(test)]
    pub(crate) held_in_close: AtomicBool,
}

impl PreparationState {
    /// The state of a scheduler of `places_per_set` places per set from `first_place`, on
    /// `config` and `topology`.
    pub(crate) fn new(
        config: &PreparationConfig,
        topology: &CpuTopology,
        first_place: usize,
        places_per_set: usize,
    ) -> Self {
        let state = Self {
            tunables: Tunables {
                helpers: AtomicU32::new(RULE),
                max_helpers: AtomicU32::new(RULE),
                classes: core::array::from_fn(|_| AtomicU8::new(CLASS_RULE)),
                stack_bytes: AtomicUsize::new(0),
                in_play_mode: AtomicU8::new(InPlayMode::Off.byte()),
                in_play_mode_written: AtomicBool::new(false),
                in_play_share: AtomicU32::new(0),
                memory_share: AtomicU32::new(0),
                warning_share: AtomicU32::new(0),
                cgroup_idle: AtomicBool::new(false),
            },
            window: AtomicU64::new(0),
            in_play_openings: AtomicU32::new(0),
            opened_at: AtomicU64::new(0),
            tracks_playing: AtomicU64::new(0),
            hardware_threads: AtomicU32::new(hardware_threads_permitted(topology)),
            occupying: AtomicU32::new(0),
            allowed: core::array::from_fn(|_| CacheAligned(AtomicU32::new(0))),
            refreshes: AtomicU64::new(0),
            service_class: AtomicU8::new(CLASS_RULE),
            admitted_most: CacheAligned(AtomicU32::new(u32::MAX)),
            in_flight: CacheAligned(AtomicU32::new(0)),
            helpers_in_flight: AtomicU32::new(0),
            ended: AtomicU64::new(0),
            taken_by_helpers: AtomicU64::new(0),
            taken_by_others: AtomicU64::new(0),
            memory: memory::MemoryBound::new(config),
            guard: guard::Guard::new(),
            sets: core::array::from_fn(|_| helpers::HelperSetState::new(places_per_set)),
            first_place,
            places_per_set,
            in_play_priority: AtomicU8::new(InPlayPriority::NotYet.byte()),
            cgroup: AtomicU8::new(priority::CgroupState::NotAsked.byte()),
            sampler: Mutex::new(None),
            this: std::sync::OnceLock::new(),
            due: AtomicU8::new(0),
            birth_posted: AtomicBool::new(false),
            #[cfg(test)]
            refuse_births: AtomicBool::new(false),
            #[cfg(test)]
            births_posted: AtomicU32::new(0),
            #[cfg(test)]
            helper_wakes: AtomicU32::new(0),
            #[cfg(test)]
            born_on: Mutex::new(Vec::new()),
            #[cfg(test)]
            panic_next_turn: AtomicBool::new(false),
            #[cfg(test)]
            hold_in_close: AtomicBool::new(false),
            #[cfg(test)]
            hold_at_birth: AtomicBool::new(false),
            #[cfg(test)]
            hold_woken: AtomicBool::new(false),
            #[cfg(test)]
            held_in_close: AtomicBool::new(false),
        };
        let _renewed = state.configure(config);
        state
    }

    /// Writes the values of `config` that move while it runs; says, by rank, the sets whose
    /// class changed, to be born again.
    pub(crate) fn configure(&self, config: &PreparationConfig) -> [bool; HELPER_SETS] {
        let tunables = &self.tunables;
        tunables
            .helpers
            .store(count_word(config.helpers), Ordering::Relaxed);
        tunables
            .max_helpers
            .store(count_word(config.max_helpers), Ordering::Relaxed);
        tunables
            .stack_bytes
            .store(config.helper_stack_bytes, Ordering::Relaxed);
        if tunables
            .in_play_mode
            .swap(config.in_play_mode.byte(), Ordering::AcqRel)
            != config.in_play_mode.byte()
        {
            // Another mode: what the guard learned of the old one says nothing of it.
            self.guard.reset();
        }
        tunables
            .in_play_mode_written
            .store(config.in_play_mode_written, Ordering::Relaxed);
        tunables
            .in_play_share
            .store(config.in_play_share_permille, Ordering::Relaxed);
        tunables
            .memory_share
            .store(config.memory_share_permille, Ordering::Relaxed);
        tunables
            .warning_share
            .store(config.warning_share_permille, Ordering::Relaxed);
        tunables
            .cgroup_idle
            .store(config.linux_cgroup_idle, Ordering::Relaxed);
        // A class changed: the set it rules is born again at its next rule, the old one joined
        // while it sleeps (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7, `helper_class` and `in_play_class`).
        let mut renewed = [false; HELPER_SETS];
        for (set, class) in HelperSet::ALL
            .into_iter()
            .zip([config.helper_class, config.in_play_class])
        {
            let word = class_word(class);
            if tunables.classes[set.rank()].swap(word, Ordering::AcqRel) != word {
                self.sets[set.rank()].renew();
                renewed[set.rank()] = true;
            }
        }
        self.memory.configure(config);
        self.guard.configure(&config.guard);
        renewed
    }

    /// The places of the helpers of `set`.
    pub(crate) fn places_of(&self, set: HelperSet) -> core::ops::Range<usize> {
        let start = self.first_place + set.rank() * self.places_per_set;
        start..start + self.places_per_set
    }

    /// Whether a window is open: one load.
    #[inline]
    pub(crate) fn window_open(&self) -> bool {
        window_openings(self.window.load(Ordering::Acquire)) > 0
    }

    /// Whether a track of the window open now plays.
    fn tracks_playing_now(&self) -> bool {
        let word = self.tracks_playing.load(Ordering::Acquire);
        word & TRACK_PLAYS != 0
            && word >> TRACK_BITS == window_number(self.window.load(Ordering::Acquire))
    }

    /// The set whose rule applies now: none while the window is closed; play when an opening
    /// of the kind `InPlay` is held or a track plays.
    pub(crate) fn rule(&self) -> Option<HelperSet> {
        if !self.window_open() {
            return None;
        }
        if self.in_play_openings.load(Ordering::Acquire) > 0 || self.tracks_playing_now() {
            Some(HelperSet::InPlay)
        } else {
            Some(HelperSet::LoadingScreen)
        }
    }

    /// `H` of `set`, as the last refresh wrote it: one load.
    #[inline]
    pub(crate) fn allowed(&self, set: HelperSet) -> u32 {
        self.allowed[set.rank()].load(Ordering::Acquire)
    }

    /// `H` of the set whose rule applies now; none while the window is closed.
    pub(crate) fn helpers_allowed_now(&self) -> u32 {
        self.rule().map_or(0, |set| self.allowed(set))
    }

    /// The helpers of `set` born and not left.
    fn alive(&self, set: HelperSet) -> u32 {
        self.sets[set.rank()].alive()
    }

    /// `M`: the creations the memory admits at once.
    #[inline]
    pub(crate) fn admitted_most(&self) -> u32 {
        self.admitted_most.load(Ordering::Acquire)
    }

    /// The class asked for the helpers of `set`; `None`: its rule — the class of the workers of
    /// service at the screen of loading, the lowest of the system in play.
    fn class_of(&self, set: HelperSet) -> Option<ThreadClass> {
        ThreadClass::from_byte(self.tunables.classes[set.rank()].load(Ordering::Relaxed))
    }

    /// The mode of play.
    pub(crate) fn in_play_mode(&self) -> InPlayMode {
        InPlayMode::from_byte(self.tunables.in_play_mode.load(Ordering::Relaxed))
            .unwrap_or_default()
    }

    /// The stack of a helper.
    fn stack_bytes(&self) -> usize {
        self.tunables.stack_bytes.load(Ordering::Relaxed)
    }
}

/// `P` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (a)): the hardware threads permitted to the process — the cores
/// permitted times their hardware threads, as the topology lists them —, bounded by the quota of
/// its group of control rounded down (a process slowed past its quota stops every thread, the
/// frame's included) and by a count of units the system bounds it to; at least one.
pub(crate) fn hardware_threads_permitted(topology: &CpuTopology) -> u32 {
    let mut threads = topology.levels().iter().fold(0_u32, |sum, level| {
        sum.saturating_add(u32::from(level.units_permitted))
    });
    if let Some(quota) = topology.quota() {
        let whole = t3dd_base::noise::saturated_u32_of(t3dd_base::noise::whole_of(
            quota.processors().floor(),
        ));
        threads = threads.min(whole.max(1));
    }
    if let Some(bound) = topology.units_bound() {
        threads = threads.min(bound);
    }
    threads.max(1)
}

/// `count × permille / 1000`, rounded down.
fn share_down(count: u32, permille: u32) -> u32 {
    t3dd_base::noise::saturated_u32_of(u64::from(count) * u64::from(permille) / PERMILLE)
}

/// `count × permille / 1000`, rounded up.
fn share_up(count: u32, permille: u32) -> u32 {
    t3dd_base::noise::saturated_u32_of((u64::from(count) * u64::from(permille)).div_ceil(PERMILLE))
}

/// What the rules of `H` read, at one moment.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RuleInputs {
    /// `P`.
    pub(crate) hardware_threads: u32,
    /// `f`, `s`: the workers of frame and of service applied.
    pub(crate) frame: u32,
    pub(crate) service: u32,
    /// `occ`: the threads that occupy a core during the frame.
    pub(crate) occupying: u32,
    /// `task.preparation.helpers`, `task.preparation.max_helpers` (`RULE` for the rule).
    pub(crate) helpers: u32,
    pub(crate) max_helpers: u32,
    /// The mode of play and its share.
    pub(crate) mode: InPlayMode,
    pub(crate) in_play_share: u32,
    /// What the guard allows now, in `guarded_all`.
    pub(crate) guard_allows: u32,
}

impl RuleInputs {
    /// The ceiling of every set: `task.preparation.max_helpers`, `P` by its rule.
    fn ceiling(&self) -> u32 {
        if self.max_helpers == RULE {
            self.hardware_threads
        } else {
            self.max_helpers
        }
    }

    /// The helpers the rule of `set` gives before the pressure of memory and the guard: the
    /// size the set is born with.
    pub(crate) fn born_size(&self, set: HelperSet) -> u32 {
        let wanted = match set {
            HelperSet::LoadingScreen => {
                if self.helpers == RULE {
                    // `H = P − s`, at least one from two hardware threads permitted.
                    let least = least_helpers(self.hardware_threads);
                    self.hardware_threads
                        .saturating_sub(self.service)
                        .max(least)
                } else {
                    self.helpers
                }
            }
            HelperSet::InPlay => match self.mode {
                InPlayMode::Off => 0,
                // Only the hardware threads no worker nor occupying thread holds: the §3.3 as it
                // reads (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (a)).
                InPlayMode::FreeThreads => self.hardware_threads.saturating_sub(
                    self.frame
                        .saturating_add(self.service)
                        .saturating_add(self.occupying),
                ),
                InPlayMode::GuardedAll => {
                    share_up(self.hardware_threads, self.in_play_share).saturating_sub(self.service)
                }
            },
        };
        wanted.min(self.ceiling())
    }

    /// `H` of `set` under `pressure`, the guard read in `guarded_all`.
    pub(crate) fn allowed(&self, set: HelperSet, pressure: MemoryPressure, warning: u32) -> u32 {
        let born = self.born_size(set);
        let guarded = if set == HelperSet::InPlay && self.mode == InPlayMode::GuardedAll {
            born.min(self.guard_allows)
        } else {
            born
        };
        match pressure {
            MemoryPressure::Normal => guarded,
            MemoryPressure::Warning => share_down(guarded, warning),
            MemoryPressure::Critical => 0,
        }
    }
}

impl Shared {
    /// What the rules of `H` read now.
    pub(crate) fn preparation_inputs(&self) -> RuleInputs {
        let state = &self.preparation;
        RuleInputs {
            hardware_threads: state.hardware_threads.load(Ordering::Relaxed),
            frame: self.family_size(Family::Frame),
            service: self.family_size(Family::Service),
            occupying: state.occupying.load(Ordering::Relaxed),
            helpers: state.tunables.helpers.load(Ordering::Relaxed),
            max_helpers: state.tunables.max_helpers.load(Ordering::Relaxed),
            mode: state.in_play_mode(),
            in_play_share: state.tunables.in_play_share.load(Ordering::Relaxed),
            guard_allows: state.guard.allows(),
        }
    }
}

/// Writes `H` of each set and `M` again, from what they read now. Lock-free — the conductor's report
/// of a stage calls it through the guard —, so two refreshes may cross: each numbers itself
/// before it reads, and one that finds a later number after its writes computes again, so that
/// the last writes are always those of values read after the last change. Then: a raise wakes a
/// helper or a worker of service for a step waiting; a fall, with a step waiting, a worker of
/// service — the helpers it may have counted on can no longer take it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6).
pub(crate) fn refresh(shared: &Shared) {
    let state = &shared.preparation;
    let (mut raised, mut lowered) = (false, false);
    loop {
        let number = state.refreshes.fetch_add(1, Ordering::SeqCst) + 1;
        let inputs = shared.preparation_inputs();
        let pressure = state.memory.pressure();
        let warning = state.tunables.warning_share.load(Ordering::Relaxed);
        let rule = state.rule();
        let places = t3dd_base::noise::saturated_u32(state.places_per_set);
        for set in HelperSet::ALL {
            let allowed = if rule == Some(set) {
                inputs.allowed(set, pressure, warning).min(places)
            } else {
                0
            };
            let before = state.allowed[set.rank()].swap(allowed, Ordering::SeqCst);
            raised |= allowed > before;
            lowered |= allowed < before;
        }
        let share = state.tunables.memory_share.load(Ordering::Relaxed);
        let most = state.memory.admitted_most(share);
        let before = state.admitted_most.swap(most, Ordering::SeqCst);
        raised |= most > before;
        lowered |= most < before;
        if state.refreshes.load(Ordering::SeqCst) == number {
            break;
        }
    }
    if !(raised || lowered) {
        return;
    }
    fence(Ordering::SeqCst);
    // Nothing waits: nobody woken (DEC-080) — `wake_for_shelf` reads the shelves itself.
    if raised {
        wake_for_shelf(shared);
    } else if holds(shared) {
        wake_service_for_shelf(shared);
    }
}

/// Whether a creation may start now: `in_flight < limit`, the rule of the bound of memory written
/// once — the engine reads it on its atomics, the model of the wakes on the checker's.
#[inline]
pub(crate) const fn admits_by(in_flight: u32, limit: u32) -> bool {
    in_flight < limit
}

/// Whether a creation may start now, by the bound of memory.
#[inline]
pub(crate) fn admits(shared: &Shared) -> bool {
    let state = &shared.preparation;
    admits_by(
        state.in_flight.load(Ordering::SeqCst),
        state.admitted_most(),
    )
}

/// Who took a step of preparation: what its end gives back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Taker {
    /// A helper of preparation.
    Helper,
    /// A worker of service, or an attached thread.
    Other,
}

/// Takes a step of preparation for `taker`, within the bound of memory: the place of a creation
/// counted before the pop, given back when the pop finds nothing. `None`: the shelf empty, or no
/// place under the bound — the step stays on the shelf, never on a lock, and the end of a
/// creation wakes who takes it.
#[inline]
pub(crate) fn take(
    shared: &Shared,
    taker: Taker,
    still_allowed: impl Fn() -> bool,
) -> Option<crate::queue::TaskRef> {
    let shelves = match taker {
        Taker::Helper => helper_shelves(shared),
        Taker::Other => SHELVES,
    };
    take_from(shared, taker, still_allowed, shelves)
}

/// Fixed (structure): the shelves of preparation, the one a person waits for first.
const SHELVES: &[Shelf] = &[Shelf::PreparationWaited, Shelf::Preparation];

/// Fixed (structure): the shelf a waited worker takes of preparation: the one a person waits for.
const WAITED_SHELVES: &[Shelf] = &[Shelf::PreparationWaited];

/// Fixed (structure): the shelf a helper takes while a waited worker is free: the steps of no
/// person.
const UNWAITED_SHELVES: &[Shelf] = &[Shelf::Preparation];

/// The shelves a helper takes now: the steps a person waits for only while every waited worker
/// alive runs a step — none free, none searching —: a step a person waits for never runs at the
/// lowest priority while a waited worker can take it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 1). A waited
/// worker searching is not counted free (its take gives its count back first, T1): read alone,
/// `waited_free` would let an awake helper take the step in that instant. A waited worker that
/// is not running always looks at the shelf again — after its step, at its wake, before it
/// sleeps —, and one leaving wakes another taker (`waited_leaves`).
#[inline]
fn helper_shelves(shared: &Shared) -> &'static [Shelf] {
    let running = shared.waited_running.load(Ordering::SeqCst);
    if shared.waited_live.load(Ordering::SeqCst) > running {
        UNWAITED_SHELVES
    } else {
        SHELVES
    }
}

/// Whether a step of preparation waits, on either shelf: each shelf read once.
#[inline]
pub(crate) fn holds(shared: &Shared) -> bool {
    !shared.globals.is_empty(Shelf::PreparationWaited)
        || !shared.globals.is_empty(Shelf::Preparation)
}

/// Whether a step a helper takes now waits (`helper_shelves`).
#[inline]
pub(crate) fn helper_holds(shared: &Shared) -> bool {
    helper_shelves(shared)
        .iter()
        .any(|shelf| !shared.globals.is_empty(*shelf))
}

/// `take`, from `shelves` in their order.
fn take_from(
    shared: &Shared,
    taker: Taker,
    still_allowed: impl Fn() -> bool,
    shelves: &[Shelf],
) -> Option<crate::queue::TaskRef> {
    if shelves.iter().all(|shelf| shared.globals.is_empty(*shelf)) {
        return None;
    }
    let state = &shared.preparation;
    let limit = state.admitted_most();
    // `SeqCst`: the count a sleeper of service reads in its last look (`sleeper_work`).
    let before = state
        .in_flight
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |held| {
            admits_by(held, limit).then_some(held + 1)
        })
        .ok()?;
    if before == 0 {
        // A burst begins: its samples of memory with it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 9 (c)).
        memory::burst_begins(shared);
    }
    // Read again once the place is held: a helper whose `H` fell meanwhile gives it back.
    if !still_allowed() {
        give_place_back(shared);
        return None;
    }
    let popped = shelves
        .iter()
        .find_map(|shelf| crate::job::take_shelf(shared, *shelf));
    match popped {
        Some(task) => {
            match taker {
                Taker::Helper => {
                    state.helpers_in_flight.fetch_add(1, Ordering::AcqRel);
                    state.taken_by_helpers.fetch_add(1, Ordering::Relaxed);
                }
                Taker::Other => {
                    state.taken_by_others.fetch_add(1, Ordering::Relaxed);
                }
            }
            Some(task)
        }
        None => {
            // Taken by another meanwhile: the place given back.
            give_place_back(shared);
            None
        }
    }
}

/// A place under the bound taken for no step given back: a barrier, then, a step waiting, its
/// taker woken — a taker that read the bound full meanwhile is asleep (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6).
fn give_place_back(shared: &Shared) {
    shared.preparation.in_flight.fetch_sub(1, Ordering::SeqCst);
    fence(Ordering::SeqCst);
    wake_for_shelf(shared);
}

/// The step of a creation `taker` took ended: its place under the bound given back, the
/// creation counted, then a barrier, and who takes a step left on the shelf is woken.
pub(crate) fn creation_ended(shared: &Shared, taker: Taker) {
    let state = &shared.preparation;
    if taker == Taker::Helper {
        state.helpers_in_flight.fetch_sub(1, Ordering::AcqRel);
    }
    state.ended.fetch_add(1, Ordering::Relaxed);
    state.in_flight.fetch_sub(1, Ordering::SeqCst);
    fence(Ordering::SeqCst);
    wake_for_shelf(shared);
    // A birth refused and kept is asked again here too: a screen of loading without any run of a
    // frame band would otherwise leave a place empty (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). One load when none
    // waits; off the image, as every step of preparation.
    birth_if_due(shared, state.due.load(Ordering::Acquire));
}

/// Fixed (structure): the bit of `PreparationState::due` that keeps a birth asked and not posted.
const BIRTH_DUE: u8 = 1;
/// Fixed (structure): the bit of `PreparationState::due` that gives the close of a run a step left
/// to a helper below the service.
const SERVICE_DUE: u8 = 2;

impl PreparationState {
    /// Tests only: whether a birth asked is kept, not posted yet.
    #[cfg(test)]
    pub(crate) fn birth_due(&self) -> bool {
        self.due.load(Ordering::Acquire) & BIRTH_DUE != 0
    }

    /// Keeps a birth asked: a bit raised, the other kept.
    fn keep_birth(&self) {
        self.due.fetch_or(BIRTH_DUE, Ordering::AcqRel);
    }

    /// Takes the birth kept, if one was: whether it was.
    fn take_birth(&self) -> bool {
        self.due.fetch_and(!BIRTH_DUE, Ordering::AcqRel) & BIRTH_DUE != 0
    }
}

/// Wakes who takes a step of the shelves of preparation, nothing when both are empty: a waited
/// worker free first for a step a person waits for; then, for what is left, a helper of the set
/// whose rule applies, asleep and allowed, and, when none was or another step is left, a sleeper
/// of service by the rule of the indivisible steps — the width is `s + H`, both families of
/// takers at work. Each shelf read once (DEC-080). Called after a barrier.
pub(crate) fn wake_for_shelf(shared: &Shared) {
    let waited = shared.globals.len(Shelf::PreparationWaited);
    let unwaited = shared.globals.len(Shelf::Preparation);
    if waited == 0 && unwaited == 0 {
        return;
    }
    // A waited worker free first, for a step a person waits for (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2): the
    // helpers add width, they take nothing from the waited workers — and none is woken for the
    // one step a waited worker was (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 1).
    let waited_woken = waited > 0
        && shared.waited_free.load(Ordering::SeqCst) > 0
        && admits(shared)
        && crate::sleep::wake_waited(shared, 0);
    let left = waited + unwaited - usize::from(waited_woken);
    if left == 0 {
        return;
    }
    let woken = helpers::wake_one(shared);
    // A helper below the service woken while no run of a frame band is open: a sleeper of service
    // beside it, since no end of a run would look (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2). While one is open, the
    // close of a run looks (`at_run_end`): for a single step, one wake per pass at most and none
    // at its post — the step may then run on the service while a later image runs, when the runs
    // overlap.
    if woken.is_none_or(|set| {
        left > 1 || (helpers_below_service(shared, set) && service_now_or_at_run_end(shared))
    }) {
        wake_service_for_shelf(shared);
    }
}

/// A step woken for a helper below the service: whether the poster wakes the service now — no
/// run of a frame band open. While one is, `SERVICE_DUE` is raised for its close, then a barrier
/// and the runs read again: a close that came meanwhile read the mark before it was raised, and
/// the poster wakes the service itself. Facing the close (the run closed, a barrier, the mark
/// read), one of the two sees the other. The mark is written only when it is down.
fn service_now_or_at_run_end(shared: &Shared) -> bool {
    if shared.runs_open.load(Ordering::SeqCst) == 0 {
        return true;
    }
    let due = &shared.preparation.due;
    if due.load(Ordering::Relaxed) & SERVICE_DUE == 0 {
        due.fetch_or(SERVICE_DUE, Ordering::SeqCst);
    }
    fence(Ordering::SeqCst);
    shared.runs_open.load(Ordering::SeqCst) == 0
}

/// The close of a run of a frame band, each one, not only the last — the runs of images that
/// overlap may never bring the count to zero: a birth asked and never posted is asked again
/// (`birth_if_due`), and a step of preparation posted during a run for a helper below the service
/// (`SERVICE_DUE`), still on the shelf within the bound of memory, wakes one worker of service, so
/// that no step waits for a helper the system keeps off the cores more than one pass (amendment
/// 81 point 2). Without a worker of service, the close of the last run wakes an attached
/// participant for the shelf itself. Called after the barrier of the close: one word read when
/// nothing is due (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 3); the mark taken before the shelf is read.
#[inline]
pub(crate) fn at_run_end(shared: &Shared) {
    let state = &shared.preparation;
    let word = state.due.load(Ordering::SeqCst);
    if word == 0 {
        return;
    }
    birth_if_due(shared, word);
    if word & SERVICE_DUE == 0
        || state.due.fetch_and(!SERVICE_DUE, Ordering::SeqCst) & SERVICE_DUE == 0
    {
        return;
    }
    // The mark taken, a barrier before the shelf is read: either the poster's barrier comes first,
    // and its step is seen here, or this one does, and the poster sees the mark down and raises it
    // again (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2); the read-modify-write alone does not order the later reads on
    // every machine.
    std::sync::atomic::fence(Ordering::SeqCst);
    if shared.family_size(Family::Service) == 0 || !holds(shared) || !admits(shared) {
        return;
    }
    if let Some(set) = state.rule()
        && state.allowed(set) > 0
        && helpers_below_service(shared, set)
        && shared.sleep.searching(Family::Service) == 0
    {
        let _woken = crate::sleep::wake_worker(shared, Family::Service, 0);
    }
}

/// Whether the helpers of `set` — the set of the rule in force, a helper of it just woken — run at
/// a class below the workers of service: the class of play left to its rule (the lowest of the
/// system, as `priority::pose` takes it), or a class chosen lower. A step woken for such a helper
/// wakes a sleeper of service beside it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2): a thread of the lowest class gets
/// a core only when the system has one to spare, and on a loaded machine may wait for one without
/// bound, while the worker of service sleeps. Two loads.
fn helpers_below_service(shared: &Shared, set: HelperSet) -> bool {
    let service = shared.tunables.class_of(Family::Service).priority();
    // The class of play left to its rule is the lowest: below a service above the lowest only.
    shared.preparation.class_of(set).map_or(
        set == HelperSet::InPlay && service > ThreadClass::Idle.priority(),
        |class| class.priority() < service,
    )
}

/// Whether a waited worker takes the shelf of preparation now: while the steps a person waits for
/// go there — helpers may take them under the rule in force (`H > 0`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2) —,
/// a step waits and the bound of memory admits one. Read by its take and the last look of its
/// sleep, after their barriers.
pub(crate) fn waited_takes(shared: &Shared) -> bool {
    !shared.globals.is_empty(Shelf::PreparationWaited) && admits(shared)
}

/// A step of preparation for a waited worker: within the bound of memory, while the steps a person
/// waits for go to the shelf of preparation (`waited_takes`).
pub(crate) fn take_for_waited(shared: &Shared) -> Option<crate::participant::Found> {
    take_from(shared, Taker::Other, || true, WAITED_SHELVES).map(|task| crate::participant::Found {
        task,
        band: Shelf::PreparationWaited.band(),
        blocking: false,
        preparation: Some(Taker::Other),
    })
}

/// Wakes a sleeper of service for a step of the shelf of preparation, by the rule of the
/// indivisible steps. Called after a barrier.
fn wake_service_for_shelf(shared: &Shared) {
    if crate::participant::indivisible_takeable(shared) {
        crate::sleep::notify(shared, Family::Service, 0);
    }
}

/// The value of an opening of the window of preparation (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2): the window closes
/// with the fall, or the `close`, of its last value.
pub struct PreparationWindow {
    shared: Arc<Shared>,
    kind: WindowKind,
    open: bool,
    /// The number of the window it opened.
    number: u64,
}

impl core::fmt::Debug for PreparationWindow {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PreparationWindow")
            .field("kind", &self.kind)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

/// Opens a window of `kind` on `shared` (`Scheduler::open_preparation_window`). Off the frame:
/// the first opening may make threads and arm the timer of the samples of memory.
pub(crate) fn open_window(shared: &Arc<Shared>, kind: WindowKind) -> PreparationWindow {
    let state = &shared.preparation;
    if kind == WindowKind::InPlay {
        state.in_play_openings.fetch_add(1, Ordering::AcqRel);
    }
    // One exchange: a first opening takes a new number, the others count one more on it — the
    // number a value holds is always that of the window it opened.
    let before = state
        .window
        .try_update(Ordering::AcqRel, Ordering::Acquire, |word| {
            Some(if window_openings(word) == 0 {
                ((window_number(word) + 1) << OPENING_BITS) | 1
            } else {
                word + 1
            })
        })
        .unwrap_or_else(|word| word);
    let first = window_openings(before) == 0;
    // The number of the window it opened: held by this opening, it moves no more until it closes.
    let number = window_number(before) + u64::from(first);
    if first {
        state
            .opened_at
            .store(shared.clock.now().0, Ordering::Release);
        state
            .occupying
            .store(shared.threads.occupying(), Ordering::Relaxed);
        // A new window learns its guard anew, at its own number: a report of an older one
        // never writes in it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 8).
        state.guard.reset_for(number);
        memory::prepare_samples(shared);
        // Creations already in flight: their burst is measured from now (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6).
        if state.in_flight.load(Ordering::SeqCst) > 0 {
            memory::burst_begins(shared);
        }
    }
    born_and_refreshed(shared);
    PreparationWindow {
        shared: Arc::clone(shared),
        kind,
        open: true,
        number,
    }
}

/// The task that makes the set the rule applies to now born, off the calling thread.
static BIRTH: crate::fixed::TaskKind = crate::fixed::TaskKind {
    name: "task.preparation.birth",
    run: birth_task,
};

/// The body of `BIRTH`: the set the rule applies to born, on a thread of service.
fn birth_task(ctx: &crate::participant::TaskContext<'_>, _payload: crate::fixed::TaskPayload) {
    // Begun: a helper that leaves from now on posts again, its place perhaps passed over below.
    // A barrier between, as the helper has between its place given back and its look.
    ctx.shared
        .preparation
        .birth_posted
        .store(false, Ordering::SeqCst);
    fence(Ordering::SeqCst);
    if let Some(shared) = ctx.shared.preparation.this.get().and_then(Weak::upgrade) {
        born_and_refreshed(&shared);
    }
}

/// Asks the birth of the set the rule applies to now from a task of service (`BIRTH`): never
/// for a set with no place missing or of no helper, never without a worker of service — a
/// frame worker or the conductor would run it. Refused — the reserve full —, without a worker
/// of service, or another `BIRTH` pending, the ask is kept, and asked again at the close of the
/// next run of a frame band or at the end of a creation (`birth_if_due`); an opening or an
/// application makes the set born meanwhile (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 5).
///
/// It never lowers the mark of a birth kept: its caller took it first (`take_birth`), so that a
/// helper that leaves and keeps its own refused ask meanwhile is never undone (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
/// point 1); it raises it again only when its own post did not go.
fn ask_birth(shared: &Shared) {
    let state = &shared.preparation;
    let Some(set) = state.rule() else {
        return;
    };
    // A place missing, not a helper alive: a set renewed half born again keeps its ask
    // (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
    if state.sets[set.rank()].alive() >= shared.preparation_inputs().born_size(set) {
        return;
    }
    if !post_birth(shared) {
        state.keep_birth();
    }
}

/// The mark of a birth kept taken, then the birth asked anew (`ask_birth`).
fn ask_birth_anew(shared: &Shared) {
    let _taken = shared.preparation.take_birth();
    ask_birth(shared);
}

/// A helper of a set renewed left, its rule still in force: the new set is asked from a task of
/// service (`BIRTH`), never made on the thread that leaves (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). A thread made
/// there would start at its class — under Linux and Android a niceness or `SCHED_IDLE` it could
/// not leave for a higher class without a privilege ([sched(7)]) —, and the birth would wait for
/// the lowest class to be given a core: on a loaded machine, as long as the system keeps it off.
/// The workers of service run at a class never below that of a set (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (b)).
/// Asked even while helpers of the old set live — each one that leaves frees its own place —, one
/// `BIRTH` at a time; refused, the ask is kept, as `ask_birth`'s. Without a worker of service, the
/// helper makes the set itself, as before: nobody runs above it then, and the set would never be
/// born again (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7 kept).
///
/// [sched(7)]: https://man7.org/linux/man-pages/man7/sched.7.html
pub(super) fn ask_birth_after_leave(shared: &Arc<Shared>) {
    let state = &shared.preparation;
    let Some(set) = state.rule() else {
        return;
    };
    if shared.preparation_inputs().born_size(set) == 0 {
        return;
    }
    if shared.family_size(Family::Service) == 0 {
        born_and_refreshed(shared);
        return;
    }
    // Its place given back, a barrier, then the look at the mark of a birth posted.
    fence(Ordering::SeqCst);
    if !post_birth(shared) {
        state.keep_birth();
    }
}

/// Posts `BIRTH`, never without a worker of service — a frame worker or the conductor would run
/// it: whether this call posted it. Refused — no worker of service, the reserve full — or finding
/// another `BIRTH` posted and not begun, `false`: the ask stays kept, since that other post may
/// yet be refused (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1).
fn post_birth(shared: &Shared) -> bool {
    if shared.family_size(Family::Service) == 0 {
        return false;
    }
    #[cfg(test)]
    if shared.preparation.refuse_births.load(Ordering::Acquire) {
        return false;
    }
    // One `BIRTH` posted and not begun answers every ask: it makes every place free at its start.
    if shared.preparation.birth_posted.swap(true, Ordering::SeqCst) {
        return false;
    }
    #[cfg(test)]
    shared
        .preparation
        .births_posted
        .fetch_add(1, Ordering::AcqRel);
    let posted = crate::participant::post_fixed_outside(
        shared,
        &BIRTH,
        crate::fixed::TaskPayload::default(),
        crate::queue::Band::Service,
    )
    .is_ok();
    if !posted {
        // Only the refusal is written back: after the post, the task may have begun already and
        // lowered the mark, which a write of `true` here would raise for good.
        shared
            .preparation
            .birth_posted
            .store(false, Ordering::SeqCst);
    }
    posted
}

/// The close of a run of a frame band, or the end of a creation, `word` the value of `due` it read:
/// a birth asked and never posted is asked again, its mark taken first. Nothing read when none
/// is kept; without a worker of service — whose ask only an opening or an application answers, by
/// making the set on their own thread (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 5) —, one word more, and while
/// a `BIRTH` posted has not begun, two: the ask stays kept for a later look, without the rule read
/// nor the mark exchanged at each close.
#[inline]
fn birth_if_due(shared: &Shared, word: u8) {
    let state = &shared.preparation;
    if word & BIRTH_DUE != 0
        && shared.family_size(Family::Service) > 0
        && !state.birth_posted.load(Ordering::Acquire)
        && state.take_birth()
    {
        ask_birth(shared);
    }
}

/// Keeps a weak hold of `shared` for the tasks of the window that make threads (`BIRTH`): set once,
/// at the start.
pub(crate) fn hold_this(shared: &Arc<Shared>) {
    let _set = shared.preparation.this.set(Arc::downgrade(shared));
}

/// The set the rule applies to now is born if it was not, then `H` and `M` written again.
fn born_and_refreshed(shared: &Arc<Shared>) {
    let state = &shared.preparation;
    // Born here: an ask still kept is answered.
    let _taken = state.take_birth();
    if let Some(set) = state.rule() {
        let size = shared.preparation_inputs().born_size(set);
        helpers::spawn_helpers_of(shared, set, size);
    }
    refresh(shared);
}

impl PreparationWindow {
    /// The kind it was opened with.
    pub fn kind(&self) -> WindowKind {
        self.kind
    }

    /// Closes this opening: the window closes with its last one. Dropping it does the same.
    pub fn close(mut self) {
        self.close_here();
    }

    fn close_here(&mut self) {
        if !core::mem::replace(&mut self.open, false) {
            return;
        }
        let shared = &self.shared;
        let state = &shared.preparation;
        if self.kind == WindowKind::InPlay {
            state.in_play_openings.fetch_sub(1, Ordering::AcqRel);
        }
        // What the window learned — its tracks, its guard — is left with its number: the next
        // window takes a new one at its first opening, so no close races an opening for it.
        let last = window_openings(state.window.fetch_sub(1, Ordering::AcqRel)) == 1;
        #[cfg(test)]
        while state.hold_in_close.load(Ordering::Acquire) {
            state.held_in_close.store(true, Ordering::Release);
            std::thread::yield_now();
        }
        if last {
            // The window closed: no helper of play allowed by its guard. What a report of it would
            // write later is refused by its number (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 3 point 3).
            state.guard.close();
            memory::disarm_sampler(shared);
        }
        refresh(shared);
    }

    /// The pressure of memory, the memory allowed to the process and its resident memory, from
    /// the reading of the facade (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.3): what the bound of memory reads.
    pub fn set_memory(&self, pressure: MemoryPressure, allowed_bytes: u64, resident_bytes: u64) {
        self.shared
            .preparation
            .memory
            .set_given(pressure, allowed_bytes, resident_bytes);
        refresh(&self.shared);
    }

    /// Whether a track plays (neither paused nor asleep, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10): a window of the kind
    /// `LoadingScreen` takes the rule of play while one does (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2). One word and
    /// a refresh, lock-free; the helpers of the rule that now applies are born by a task of
    /// service, never on the calling thread — the conductor's (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 4 M5).
    pub fn set_tracks_playing(&self, playing: bool) {
        let state = &self.shared.preparation;
        let word = (self.number << TRACK_BITS) | u64::from(playing);
        if state.tracks_playing.swap(word, Ordering::AcqRel) != word {
            refresh(&self.shared);
            ask_birth_anew(&self.shared);
        }
    }

    /// The time of work of `stage` against its own `period`, from the conductor: one atomic
    /// write of the stage, then the few comparisons of the guard (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 bis).
    pub fn report_stage(&self, stage: GuardStage, work: NanoDuration, period: NanoDuration) {
        guard::report(&self.shared, self.number, stage, work, period);
    }
}

impl Drop for PreparationWindow {
    fn drop(&mut self) {
        self.close_here();
    }
}

/// The width of preparation (`Scheduler::preparation_width`): `min(s + H, M)`, `H` of the set
/// whose rule applies; outside a window, `min(s, M)`.
pub(crate) fn width(shared: &Shared) -> u32 {
    let state = &shared.preparation;
    // `H` within the helpers alive: one not born yet, or gone, takes nothing.
    let helpers = state
        .rule()
        .map_or(0, |set| state.allowed(set).min(state.alive(set)));
    shared
        .family_size(Family::Service)
        .saturating_add(helpers)
        .min(state.admitted_most())
}

/// An application of the settings: the new values, `P` read again on `topology`, the threads
/// that occupy a core read again, then the set whose rule applies born and `H` written again.
pub(crate) fn apply(shared: &Arc<Shared>, config: &PreparationConfig, topology: &CpuTopology) {
    let state = &shared.preparation;
    let mut renewed = state.configure(config);
    // The set of the screen of loading that follows the class of the workers of service is born
    // again when that class changes, as for its own (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7).
    let service = shared.tunables.class_of(Family::Service).byte();
    let before = state.service_class.swap(service, Ordering::AcqRel);
    if before != service && state.class_of(HelperSet::LoadingScreen).is_none() {
        state.sets[HelperSet::LoadingScreen.rank()].renew();
        renewed[HelperSet::LoadingScreen.rank()] = true;
    }
    state
        .hardware_threads
        .store(hardware_threads_permitted(topology), Ordering::Relaxed);
    state
        .occupying
        .store(shared.threads.occupying(), Ordering::Relaxed);
    // A set to be born again: its helpers asleep are woken to leave.
    for set in HelperSet::ALL {
        if renewed[set.rank()] {
            helpers::wake_set(shared, set);
        }
    }
    if state.window_open() {
        born_and_refreshed(shared);
    } else {
        refresh(shared);
    }
}

/// The class of the workers of service resolved at the start, noted for the set of the screen of
/// loading that follows it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 2 point 5).
pub(crate) fn note_service_class(shared: &Shared) {
    shared.preparation.service_class.store(
        shared.tunables.class_of(Family::Service).byte(),
        Ordering::Release,
    );
}

/// The stop, once its workers and helpers left: what the helpers made outside the process given
/// back (the sub-group of `cpu.idle`).
pub(crate) fn after_stop() {
    priority::after_stop();
}

/// The stop: every helper woken to leave, the sampler disarmed.
pub(crate) fn stop(shared: &Shared) {
    helpers::wake_all(shared);
    memory::disarm_sampler(shared);
}

/// What `task.preparation.status` reads (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 8).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PreparationReading {
    pub(crate) open: bool,
    pub(crate) kind: WindowKind,
    pub(crate) opened_for: NanoDuration,
    pub(crate) tracks_playing: bool,
    pub(crate) rule: Option<HelperSet>,
    pub(crate) width: u32,
    pub(crate) helpers_allowed: u32,
    pub(crate) admitted_most: u32,
    pub(crate) in_flight: u32,
    pub(crate) estimate_bytes: u64,
    pub(crate) estimate_source: EstimateSource,
    pub(crate) in_play_mode: InPlayMode,
    pub(crate) in_play_mode_written: bool,
    pub(crate) in_play_priority: InPlayPriority,
    pub(crate) cgroup: &'static str,
    pub(crate) guard: GuardStatus,
    pub(crate) sets: [helpers::SetReading; HELPER_SETS],
    pub(crate) taken_by_helpers: u64,
    pub(crate) taken_by_others: u64,
    pub(crate) hardware_threads: u32,
}

/// The reading of `task.preparation.status`, off the frame.
pub(crate) fn reading(shared: &Shared) -> PreparationReading {
    let state = &shared.preparation;
    let open = state.window_open();
    let rule = state.rule();
    let now = shared.clock.now();
    PreparationReading {
        open,
        kind: if state.in_play_openings.load(Ordering::Acquire) > 0 {
            WindowKind::InPlay
        } else {
            WindowKind::LoadingScreen
        },
        opened_for: if open {
            now.saturating_since(Nanos(state.opened_at.load(Ordering::Acquire)))
        } else {
            NanoDuration(0)
        },
        tracks_playing: state.tracks_playing_now(),
        rule,
        width: width(shared),
        helpers_allowed: state.helpers_allowed_now(),
        admitted_most: state.admitted_most(),
        in_flight: state.in_flight.load(Ordering::Acquire),
        estimate_bytes: state.memory.estimate(),
        estimate_source: state.memory.source(),
        in_play_mode: state.in_play_mode(),
        in_play_mode_written: state.tunables.in_play_mode_written.load(Ordering::Relaxed),
        in_play_priority: InPlayPriority::of(state.in_play_priority.load(Ordering::Acquire)),
        cgroup: priority::CgroupState::of(state.cgroup.load(Ordering::Acquire)).name(),
        guard: state.guard.status(),
        sets: HelperSet::ALL.map(|set| helpers::set_reading(shared, set)),
        taken_by_helpers: state.taken_by_helpers.load(Ordering::Relaxed),
        taken_by_others: state.taken_by_others.load(Ordering::Relaxed),
        hardware_threads: state.hardware_threads.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind has its own word and its own name, read back from its byte, the names as the
    /// arguments of the commands write them.
    #[test]
    fn each_kind_has_one_word_and_one_name() {
        for kind in WindowKind::ALL {
            assert_eq!(WindowKind::from_byte(kind.byte()), Some(kind));
        }
        assert_eq!(WindowKind::LoadingScreen.word(), 0);
        assert_eq!(WindowKind::InPlay.word(), 1);
        assert_eq!(WindowKind::LoadingScreen.name(), "loading_screen");
        assert_eq!(WindowKind::InPlay.name(), "in_play");
    }

    fn inputs(hardware_threads: u32, frame: u32, service: u32) -> RuleInputs {
        RuleInputs {
            hardware_threads,
            frame,
            service,
            occupying: 0,
            helpers: RULE,
            max_helpers: RULE,
            mode: InPlayMode::Off,
            in_play_share: 1000,
            guard_allows: 0,
        }
    }

    /// The table of `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 10, calculated: at the screen of loading `P − s`, at
    /// least one from two hardware threads; in play, nothing at `off`; the free hardware threads
    /// at `free_threads`; the share less `s`, at most what the guard allows, at `guarded_all`.
    /// Fault planted: the screen of loading counted on the frame workers alone, 15 helpers in
    /// place of 31.
    #[test]
    fn the_rule_gives_the_table() {
        // 16 cores / 32 threads: `P` 32, `s` 1, 15 frame workers.
        let mut machine = inputs(32, 15, 1);
        assert_eq!(machine.born_size(HelperSet::LoadingScreen), 31);
        assert_eq!(machine.born_size(HelperSet::InPlay), 0);
        machine.mode = InPlayMode::FreeThreads;
        assert_eq!(machine.born_size(HelperSet::InPlay), 16);
        machine.mode = InPlayMode::GuardedAll;
        assert_eq!(machine.born_size(HelperSet::InPlay), 31);
        assert_eq!(
            machine.allowed(HelperSet::InPlay, MemoryPressure::Normal, 500),
            0,
            "the guard starts from zero"
        );
        machine.guard_allows = 4;
        assert_eq!(
            machine.allowed(HelperSet::InPlay, MemoryPressure::Normal, 500),
            4
        );
        // Two cores of one level: one helper at the screen of loading.
        assert_eq!(inputs(2, 1, 1).born_size(HelperSet::LoadingScreen), 1);
        // One core: none.
        assert_eq!(inputs(1, 1, 1).born_size(HelperSet::LoadingScreen), 0);
        // The pressure: half at `warning`, none at `critical`.
        let loading = inputs(12, 8, 4);
        assert_eq!(
            loading.allowed(HelperSet::LoadingScreen, MemoryPressure::Warning, 500),
            4
        );
        assert_eq!(
            loading.allowed(HelperSet::LoadingScreen, MemoryPressure::Critical, 500),
            0
        );
    }

    /// A scheduler of the tests on four cores, its in-play mode `mode`.
    fn started(mode: InPlayMode) -> crate::Scheduler {
        let mut config = crate::SchedulerConfig::for_tests(1, 1);
        config.preparation.in_play_mode = mode;
        started_as(&config)
    }

    /// A scheduler of `config` on four cores.
    fn started_as(config: &crate::SchedulerConfig) -> crate::Scheduler {
        crate::Scheduler::start(config, &t3dd_topology::test_support::one_level_machine(4))
            .unwrap_or_else(|error| panic!("{error}"))
    }

    /// Opens a window of the screen of loading on `scheduler` and waits until the three helpers
    /// of its set live and sleep: the window, and its set.
    fn loading_window_asleep(
        scheduler: &crate::Scheduler,
    ) -> (PreparationWindow, &helpers::HelperSetState) {
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let set = &scheduler.shared.preparation.sets[HelperSet::LoadingScreen.rank()];
        assert!(crate::participant::until(|| {
            set.alive() == 3
                && set
                    .asleep
                    .iter()
                    .take(3)
                    .all(|asleep| asleep.load(Ordering::SeqCst))
        }));
        (window, set)
    }

    /// A helper ends the stage of its arena before it sleeps: what its steps wrote goes, and a trim
    /// asked is served, in a host that ends no stage. Fault posed: no `end_arena` in its turns.
    #[test]
    fn a_helper_ends_its_arena_before_it_sleeps() {
        let mut config = crate::SchedulerConfig::for_tests(1, 1);
        config.preparation.in_play_mode = InPlayMode::Off;
        config.arena_initial_bytes = Some(4096);
        let scheduler = started_as(&config);
        let (window, _set) = loading_window_asleep(&scheduler);
        let published = scheduler
            .shared
            .slots
            .iter()
            .filter(|slot| slot.occupant() == crate::participant::Occupant::PreparationHelper)
            .filter(|slot| slot.state.arena_capacity.load(Ordering::Relaxed) >= 4096)
            .count();
        assert_eq!(published, 3);
        window.close();
    }

    /// The set of the screen of loading renewed, its births refused: every helper gone and the ask
    /// kept. The refusal lifted when the lift returned drops.
    fn renewed_with_birth_kept(shared: &Shared) -> t3dd_base::test_support::Lift<'_> {
        let set = &shared.preparation.sets[HelperSet::LoadingScreen.rank()];
        let refused = t3dd_base::test_support::Lift::holding(&shared.preparation.refuse_births);
        set.renew();
        helpers::wake_set(shared, HelperSet::LoadingScreen);
        assert!(crate::participant::until(
            || set.alive() == 0 && shared.preparation.birth_due()
        ));
        refused
    }

    /// Posts one indivisible step of preparation of `priority`: the mark it sets when it ran.
    fn post_step(
        scheduler: &crate::Scheduler,
        priority: t3dd_command::JobPriority,
    ) -> Arc<AtomicBool> {
        let ran = Arc::new(AtomicBool::new(false));
        let traits = crate::JobTraits {
            priority,
            blocking: false,
            indivisible: true,
            preparation: true,
        };
        let posted = scheduler
            .job_spawner()
            .spawn_job(Box::new(Ran(Arc::clone(&ran))), traits);
        assert!(posted.is_ok());
        ran
    }

    /// The reset of the peak, which takes the lock of writing of the space of addresses, is never
    /// asked in play; at the screen of loading, once per burst (`no_clear_refs_write_in_play`).
    /// Fault planted: a sample that resets under any rule asks one in play.
    #[test]
    fn no_clear_refs_write_in_play() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let before = shared.preparation.memory.resets.load(Ordering::Acquire);
        let window = scheduler.open_preparation_window(WindowKind::InPlay);
        shared.preparation.in_flight.store(1, Ordering::SeqCst);
        memory::sample(shared);
        memory::sample(shared);
        assert_eq!(
            shared.preparation.memory.resets.load(Ordering::Acquire),
            before,
            "a reset in play"
        );
        shared.preparation.in_flight.store(0, Ordering::SeqCst);
        memory::sample(shared);
        window.close();
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        shared.preparation.in_flight.store(1, Ordering::SeqCst);
        memory::sample(shared);
        assert_eq!(
            shared.preparation.memory.resets.load(Ordering::Acquire),
            before + 1
        );
        shared.preparation.in_flight.store(0, Ordering::SeqCst);
        memory::sample(shared);
        window.close();
    }

    /// The helpers of play take the lowest priority the system lets pose, and say what they took
    /// — `SCHED_IDLE`, or its refusal and the class `idle` (`in_play_helpers_take_the_lowest_class`,
    /// `blocked_idle_policy_is_said`, `failed_nice_after_idle_policy_is_not_a_refusal`).
    /// Fault planted: the priority asked said in place of the one taken, the status lying on a refusal.
    #[test]
    fn in_play_helpers_say_the_priority_they_took() {
        let scheduler = started(InPlayMode::FreeThreads);
        let shared = &scheduler.shared;
        // The answer of the classes given by the test, every class taken: a thread really posed
        // at `idle` may not run for a long while on a loaded machine (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), and the test
        // would wait for it. The policies outside the classes (`SCHED_IDLE`) are posed for real.
        shared.class_test.take_every_class();
        let window = scheduler.open_preparation_window(WindowKind::InPlay);
        let said =
            || InPlayPriority::of(shared.preparation.in_play_priority.load(Ordering::Acquire));
        assert!(crate::participant::until(
            || said() != InPlayPriority::NotYet
        ));
        let taken = said();
        if cfg!(any(target_os = "linux", target_os = "android")) {
            assert!(
                matches!(
                    taken,
                    InPlayPriority::IdlePolicy | InPlayPriority::IdlePolicyRefused
                ),
                "{taken:?}"
            );
        } else if cfg!(target_os = "ios") {
            assert_eq!(taken, InPlayPriority::NormalPolicyLowest);
        } else {
            assert_eq!(taken, InPlayPriority::LowestClass);
        }
        window.close();
    }

    /// A panic of the turns of a helper themselves, out of any step and of the fall of any job:
    /// its frontier gives its place, its count, its record and its claim back, and the stop ends
    /// with no helper left; the worker of service at rest, held in its place by the test, is not
    /// waited for (`StopReport::workers_left`) (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 2). Fault planted before it: no frontier — the
    /// helper died holding its place, and the stop waited for it forever.
    #[test]
    fn a_panic_in_the_turns_of_a_helper_gives_everything_back() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let held = &shared.preparation.sets[HelperSet::LoadingScreen.rank()];
        assert!(crate::participant::until(|| held.alive() == 3));
        shared
            .preparation
            .panic_next_turn
            .store(true, Ordering::Release);
        // The helpers woken: one turns, and panics.
        helpers::wake_set(shared, HelperSet::LoadingScreen);
        assert!(crate::participant::until(|| held.alive() == 2));
        window.close();
        assert!(until_service_asleep(&scheduler));
        let service: Vec<_> = shared
            .slots
            .iter()
            .filter(|slot| slot.occupant() == crate::participant::Occupant::ServiceWorker)
            .collect();
        assert_eq!(service.len(), 1);
        let leaving = t3dd_base::test_support::Lift::holding(&service[0].state.hold_giving_back);
        let report = scheduler.stop_here();
        assert_eq!(report.workers_left, 1, "{report:?}");
        assert!(service[0].occupant() == crate::participant::Occupant::ServiceWorker);
        assert_eq!(held.alive(), 0);
        drop(leaving);
    }

    /// A close that crosses a first opening never takes from the new window what it learned: the
    /// tracks a new window says play stay its own (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 2 point 8). Fault planted
    /// before it: the last close forgot the tracks after the new window said them.
    #[test]
    fn a_close_crossing_an_opening_leaves_its_tracks() {
        let scheduler = std::sync::Arc::new(started(InPlayMode::Off));
        let shared = std::sync::Arc::clone(&scheduler.shared);
        let first = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        shared
            .preparation
            .hold_in_close
            .store(true, Ordering::Release);
        let closing = std::thread::spawn(move || first.close());
        assert!(crate::participant::until(|| shared
            .preparation
            .held_in_close
            .load(Ordering::Acquire)));
        let next = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        next.set_tracks_playing(true);
        shared
            .preparation
            .hold_in_close
            .store(false, Ordering::Release);
        assert!(closing.join().is_ok());
        assert_eq!(
            shared.preparation.rule(),
            Some(HelperSet::InPlay),
            "the close forgot the tracks of the next window"
        );
        next.close();
    }

    /// The class of service resolved at the start is noted: the first application that changes it
    /// renews the set of the screen of loading that follows it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 2 point 5).
    /// Fault planted before it: the class unknown until the first application, which renewed
    /// nothing.
    #[test]
    fn the_class_of_service_at_the_start_is_followed() {
        let mut config = crate::SchedulerConfig::for_tests(1, 1);
        config.service_class = Some(ThreadClass::Standard);
        let topology = t3dd_topology::test_support::one_level_machine(4);
        let scheduler =
            crate::Scheduler::start(&config, &topology).unwrap_or_else(|error| panic!("{error}"));
        let set = &scheduler.shared.preparation.sets[HelperSet::LoadingScreen.rank()];
        let before = set.generation();
        config.service_class = Some(ThreadClass::Economy);
        let _ = scheduler.apply(&config, &topology);
        assert_eq!(set.generation(), before + 1, "the set was not renewed");
    }

    /// Creations already in flight at the first opening: the sampler is armed at once, their
    /// burst measured (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 2 point 6). Fault planted before it: armed only at a
    /// later passage from none to one.
    #[test]
    fn a_window_opened_on_creations_in_flight_samples_them() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        shared
            .preparation
            .memory
            .measure_in_tests
            .store(true, Ordering::Release);
        shared.preparation.in_flight.store(1, Ordering::SeqCst);
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let armed =
            t3dd_base::sync::MutexThroughPoison::locked(&shared.preparation.sampler).is_some();
        shared.preparation.in_flight.store(0, Ordering::SeqCst);
        window.close();
        assert!(armed, "the sampler was not armed");
    }

    /// A helper of a set renewed that leaves before it made anything makes the new set born, as
    /// one that leaves by its ordinary way (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 2 point 4). Fault planted before
    /// it: the early way left the set unborn.
    #[test]
    fn a_helper_leaving_early_makes_the_set_again() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let set = &shared.preparation.sets[HelperSet::LoadingScreen.rank()];
        // Held at their birth, before they look whether they leave; renewed meanwhile: each
        // leaves by the early way.
        shared
            .preparation
            .hold_at_birth
            .store(true, Ordering::Release);
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        // The three helpers of the set came to their birth, held there.
        assert!(crate::participant::until(|| set.births() == 3));
        let born = set.births();
        set.renew();
        shared
            .preparation
            .hold_at_birth
            .store(false, Ordering::Release);
        assert!(
            crate::participant::until(|| set.births() >= born + 3 && set.alive() == 3),
            "the set was not born again"
        );
        window.close();
    }

    /// A set renewed is born again on a thread of service, never on a helper of the old set as it
    /// leaves: a thread made there would start at its class — under Linux and Android its
    /// niceness or `SCHED_IDLE`, which it could not leave for a higher class —, and the birth
    /// would wait for the lowest class to be given a core (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). Fault planted
    /// before it: the helper that left made the new set itself.
    #[test]
    fn a_renewed_set_is_born_off_its_old_helpers() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let set = &shared.preparation.sets[HelperSet::LoadingScreen.rank()];
        assert!(crate::participant::until(
            || set.births() == 3 && set.alive() == 3
        ));
        let old = helper_threads(shared, HelperSet::LoadingScreen);
        assert_eq!(old.len(), 3);
        set.renew();
        helpers::wake_set(shared, HelperSet::LoadingScreen);
        assert!(
            crate::participant::until(|| set.births() >= 6 && set.alive() == 3),
            "the set was not born again"
        );
        let born_on =
            t3dd_base::sync::MutexThroughPoison::locked(&shared.preparation.born_on).clone();
        assert!(
            born_on.iter().all(|thread| !old.contains(thread)),
            "a helper of the old set made the new one"
        );
        window.close();
    }

    /// A step of preparation never waits for a helper of a class below the workers of service
    /// alone: the post wakes a sleeper of service beside it, so that a helper the system keeps off
    /// the cores — the lowest class on a loaded machine — holds no step (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2).
    /// Fault planted before it: the one step woke the helper only, and waited as long as it was
    /// held.
    #[test]
    fn a_step_never_waits_for_a_helper_below_the_service() {
        // The test holds the helper woken itself.
        let (scheduler, window) = helpers_below_the_service();
        let shared = &scheduler.shared;
        let held = t3dd_base::test_support::Lift::holding(&shared.preparation.hold_woken);
        let ran = post_step(&scheduler, t3dd_command::JobPriority::Background);
        assert!(
            crate::participant::until(|| ran.load(Ordering::Acquire)),
            "the step waited for a helper held off the cores"
        );
        drop(held);
        window.close();
    }

    /// A scheduler whose helpers of preparation are one class below its workers of service — not
    /// the lowest: the helpers must come to their sleep first —, with the window of a screen of
    /// loading it opened, its three helpers asleep: `P − s`, the four cores of `started_as` less
    /// its one worker of service.
    fn helpers_below_the_service() -> (crate::Scheduler, PreparationWindow) {
        let mut config = crate::SchedulerConfig::for_tests(1, 1);
        config.service_class = Some(ThreadClass::Standard);
        config.preparation.helper_class = Some(ThreadClass::Economy);
        let scheduler = started_as(&config);
        let (window, _) = loading_window_asleep(&scheduler);
        (scheduler, window)
    }

    /// How long a test looks that a step deferred to the end of a run did not run meanwhile: a
    /// worker of service woken at the post takes it well within it.
    const DEFERRED_LOOK: std::time::Duration = std::time::Duration::from_millis(50);

    /// The threads of the helpers of `set` now, read from their places.
    fn helper_threads(shared: &Shared, set: HelperSet) -> Vec<std::thread::ThreadId> {
        shared
            .preparation
            .places_of(set)
            .filter_map(|place| {
                crate::participant::read_cell(&shared.slots[place].thread, |thread| {
                    thread.as_ref().map(crate::participant::PlacedThread::id)
                })
            })
            .collect()
    }

    /// A step posted while a run of a frame band is open does not wake the service beside a helper
    /// below it: the end of a run does (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2). Fault planted: without
    /// the look at the end of the run, the step waited as long as the helper was held.
    #[test]
    fn a_step_posted_during_a_run_is_given_the_service_at_its_end() {
        let (scheduler, window) = helpers_below_the_service();
        let shared = &scheduler.shared;
        assert!(until_service_asleep(&scheduler));
        let held = t3dd_base::test_support::Lift::holding(&shared.preparation.hold_woken);
        scheduler.open_frame_run();
        let ran = post_step(&scheduler, t3dd_command::JobPriority::Background);
        std::thread::sleep(DEFERRED_LOOK);
        assert!(
            !ran.load(Ordering::Acquire),
            "the post woke the service during a run"
        );
        scheduler.close_frame_run();
        assert!(
            crate::participant::until(|| ran.load(Ordering::Acquire)),
            "the end of the run gave the step no worker of service"
        );
        drop(held);
        window.close();
    }

    /// Waits until every worker of service sleeps: its bit posed, and parked — past the last look
    /// of its sleep.
    fn until_service_asleep(scheduler: &crate::Scheduler) -> bool {
        crate::participant::until(|| crate::participant::service_asleep(scheduler))
    }

    /// Runs of images that overlap and never bring the count to zero: the close of a run that is
    /// not the last still gives a step left to a helper below the service a worker of service
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2). Fault planted: only the last close looked, and the step waited as
    /// long as the runs overlapped.
    #[test]
    fn overlapping_runs_give_the_step_the_service() {
        let (scheduler, window) = helpers_below_the_service();
        let shared = &scheduler.shared;
        assert!(until_service_asleep(&scheduler));
        let held = t3dd_base::test_support::Lift::holding(&shared.preparation.hold_woken);
        scheduler.open_frame_run();
        scheduler.open_frame_run();
        let ran = post_step(&scheduler, t3dd_command::JobPriority::Background);
        // The first image closes its run while the next one is open: the count never falls to 0.
        scheduler.close_frame_run();
        scheduler.open_frame_run();
        assert!(
            crate::participant::until(|| ran.load(Ordering::Acquire)),
            "the step waited for the last close of overlapping runs"
        );
        scheduler.close_frame_run();
        scheduler.close_frame_run();
        drop(held);
        window.close();
    }

    /// A birth refused and kept is asked again at the end of a creation, without any run of a
    /// frame band: a screen of loading keeps no place empty (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). Fault
    /// planted: asked again at the end of a run only, the set left unborn.
    #[test]
    fn a_kept_birth_is_asked_again_at_the_end_of_a_creation() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let (window, set) = loading_window_asleep(&scheduler);
        let refused = renewed_with_birth_kept(shared);
        drop(refused);
        // A step of preparation, taken by the worker of service: its end asks the birth again.
        let ran = post_step(&scheduler, t3dd_command::JobPriority::Background);
        assert!(crate::participant::until(|| ran.load(Ordering::Acquire)));
        assert!(
            crate::participant::until(|| set.alive() == 3),
            "the kept ask waited for a run that never comes"
        );
        window.close();
    }

    /// An ask that finds no place missing never lowers a mark it did not take: a helper that left
    /// and kept its refused ask meanwhile is not undone (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). Fault planted
    /// before it: the ask wrote the mark down on its way out, the kept birth lost.
    #[test]
    fn an_ask_never_lowers_a_mark_it_did_not_take() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let (window, _) = loading_window_asleep(&scheduler);
        // The set full; a helper that left kept its ask just now.
        shared.preparation.keep_birth();
        ask_birth(shared);
        assert!(
            shared.preparation.birth_due(),
            "the ask lowered a mark another kept"
        );
        window.close();
    }

    /// An ask that finds a `BIRTH` posted and not begun keeps its mark: that post may yet be
    /// refused, and the next look asks again or drops it when no place misses (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
    /// point 1). Fault planted: the ask taken for answered, dropped, a place left empty.
    #[test]
    fn an_ask_that_finds_a_birth_pending_stays_kept() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let (window, set) = loading_window_asleep(&scheduler);
        let refused = renewed_with_birth_kept(shared);
        drop(refused);
        // Another `BIRTH` said posted, and not begun: an ask that finds it posts nothing and keeps
        // its mark, that other post may yet be refused.
        shared
            .preparation
            .birth_posted
            .store(true, Ordering::SeqCst);
        ask_birth_anew(shared);
        assert!(
            shared.preparation.birth_due(),
            "the ask dropped for a birth that may be refused"
        );
        // That post never came: the next look posts.
        shared
            .preparation
            .birth_posted
            .store(false, Ordering::SeqCst);
        birth_if_due(shared, shared.preparation.due.load(Ordering::Acquire));
        assert!(crate::participant::until(|| set.alive() == 3));
        window.close();
    }

    /// The class of play left to its rule is the lowest: never below a service at the lowest
    /// itself (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2). Fault planted: every service judged above it.
    #[test]
    fn helpers_are_never_below_a_service_at_the_lowest() {
        for (service, below) in [(ThreadClass::Idle, false), (ThreadClass::Economy, true)] {
            let mut config = crate::SchedulerConfig::for_tests(1, 1);
            config.service_class = Some(service);
            let scheduler = started_as(&config);
            let shared = &scheduler.shared;
            assert_eq!(shared.tunables.class_of(Family::Service), service);
            assert_eq!(
                helpers_below_service(shared, HelperSet::InPlay),
                below,
                "{service:?}"
            );
        }
    }

    /// A birth kept while a place misses is asked again at the end of a run, though new helpers
    /// live already (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). Fault planted before it: a helper alive dropped the
    /// ask, the set left short of a helper.
    #[test]
    fn a_kept_birth_is_asked_while_a_place_misses() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let (window, set) = loading_window_asleep(&scheduler);
        let refused = renewed_with_birth_kept(shared);
        // Two of the three born again by births taken; the last ask refused, kept.
        helpers::spawn_helpers_of(shared, HelperSet::LoadingScreen, 2);
        assert!(crate::participant::until(|| set.alive() == 2));
        drop(refused);
        birth_if_due(shared, shared.preparation.due.load(Ordering::Acquire));
        assert!(
            crate::participant::until(|| set.alive() == 3),
            "the kept ask was dropped"
        );
        window.close();
    }

    /// Without a worker of service, a set renewed is still born again: the helper that leaves
    /// makes it, nobody running above it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7). Fault
    /// planted: the ask kept for a worker of service that never comes.
    #[test]
    fn a_renewed_set_without_service_is_born_again() {
        let scheduler = started_as(&crate::SchedulerConfig::for_tests(1, 0));
        let shared = &scheduler.shared;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let set = &shared.preparation.sets[HelperSet::LoadingScreen.rank()];
        let size = shared
            .preparation_inputs()
            .born_size(HelperSet::LoadingScreen);
        assert!(size > 0);
        assert!(crate::participant::until(|| set.births()
            == u64::from(size)
            && set.alive() == size));
        set.renew();
        helpers::wake_set(shared, HelperSet::LoadingScreen);
        let born_again = || set.births() >= 2 * u64::from(size) && set.alive() == size;
        assert!(
            crate::participant::until(born_again),
            "the set was never born again"
        );
        window.close();
    }

    /// A set of the lowest class renewed to a higher one: its old helpers held off the cores as
    /// a loaded machine would, then let go, the new helpers take the class asked and are born off
    /// the old ones (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). The classes are answered by the test, not posed on the
    /// threads. Fault planted: the helper that left made the new set itself.
    #[test]
    fn a_lowest_set_renewed_takes_its_class_off_its_old_helpers() {
        let mut config = crate::SchedulerConfig::for_tests(1, 1);
        config.service_class = Some(ThreadClass::Economy);
        config.preparation.helper_class = Some(ThreadClass::Idle);
        let topology = t3dd_topology::test_support::one_level_machine(4);
        let scheduler = started_as(&config);
        let shared = &scheduler.shared;
        // Every class taken as asked, none posed on a thread.
        shared.class_test.take_every_class();
        let (window, set) = loading_window_asleep(&scheduler);
        let old = helper_threads(shared, HelperSet::LoadingScreen);
        assert_eq!(old.len(), 3);
        let held = t3dd_base::test_support::Lift::holding(&shared.preparation.hold_woken);
        config.preparation.helper_class = Some(ThreadClass::Economy);
        assert!(scheduler.apply(&config, &topology).is_ok());
        assert_eq!(set.births(), 3, "a set born again under helpers held");
        drop(held);
        let listed = || {
            scheduler
                .thread_list()
                .into_iter()
                .filter(|record| {
                    record.kind == crate::ThreadKind::Preparation(HelperSet::LoadingScreen)
                })
                .collect::<Vec<_>>()
        };
        assert!(
            crate::participant::until(|| {
                let records = listed();
                set.births() >= 6
                    && set.alive() == 3
                    && records.len() == 3
                    && records
                        .iter()
                        .all(|record| record.requested == ThreadClass::Economy)
            }),
            "{:?}",
            listed()
        );
        let born_on =
            t3dd_base::sync::MutexThroughPoison::locked(&shared.preparation.born_on).clone();
        assert!(
            born_on.iter().all(|thread| !old.contains(thread)),
            "a helper of the old set made the new one"
        );
        window.close();
    }

    /// A step that holds the worker of service while `release` is raised, `began` said.
    struct Holds {
        began: Arc<AtomicBool>,
        release: Arc<AtomicBool>,
    }

    impl crate::SteppedJob for Holds {
        fn step(&mut self, _ctx: &crate::TaskContext<'_>) -> t3dd_command::JobStep {
            self.began.store(true, Ordering::Release);
            t3dd_base::test_support::held_while(&self.release);
            t3dd_command::JobStep::Done
        }
    }

    /// The helpers of a set renewed that leave while a `BIRTH` waits post no other: one task makes
    /// every place free (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). Fault planted: one task per helper that left,
    /// filling the reserve.
    #[test]
    fn a_renewed_set_posts_one_birth_at_a_time() {
        let scheduler = started(InPlayMode::Off);
        let shared = &scheduler.shared;
        let (window, set) = loading_window_asleep(&scheduler);
        // The worker of service held: the births posted wait.
        let began = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let held = t3dd_base::test_support::Lift::holding(&release);
        let traits = crate::JobTraits {
            priority: t3dd_command::JobPriority::Background,
            blocking: false,
            indivisible: true,
            preparation: false,
        };
        let posted = scheduler.job_spawner().spawn_job(
            Box::new(Holds {
                began: Arc::clone(&began),
                release: Arc::clone(&release),
            }),
            traits,
        );
        assert!(posted.is_ok());
        assert!(crate::participant::until(|| began.load(Ordering::Acquire)));
        let before = shared.preparation.births_posted.load(Ordering::Acquire);
        set.renew();
        helpers::wake_set(shared, HelperSet::LoadingScreen);
        assert!(crate::participant::until(|| set.alive() == 0));
        assert_eq!(
            shared.preparation.births_posted.load(Ordering::Acquire) - before,
            1,
            "a birth posted per helper that left"
        );
        drop(held);
        assert!(crate::participant::until(|| set.alive() == 3));
        window.close();
    }

    /// A step of preparation that says it ran.
    struct Ran(Arc<AtomicBool>);

    impl crate::SteppedJob for Ran {
        fn step(&mut self, _ctx: &crate::TaskContext<'_>) -> t3dd_command::JobStep {
            self.0.store(true, Ordering::Release);
            t3dd_command::JobStep::Done
        }
    }

    /// A scheduler of one waited worker beside a worker of service.
    fn with_a_waited_worker() -> crate::Scheduler {
        let mut config = crate::SchedulerConfig::for_tests(1, 1);
        config.service_class = Some(ThreadClass::Economy);
        config.waited_workers = 1;
        started_as(&config)
    }

    /// One step a person waits for, a waited worker free: the waited worker is woken, and no
    /// helper (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 1). Fault planted: a helper woken beside it for the
    /// same step.
    #[test]
    fn one_waited_step_wakes_no_helper() {
        let scheduler = with_a_waited_worker();
        let shared = &scheduler.shared;
        let (window, _) = loading_window_asleep(&scheduler);
        assert!(crate::participant::until(|| shared
            .waited_free
            .load(Ordering::SeqCst)
            == 1));
        let before = shared.preparation.helper_wakes.load(Ordering::Acquire);
        let ran = post_step(&scheduler, t3dd_command::JobPriority::Interactive);
        assert!(crate::participant::until(|| ran.load(Ordering::Acquire)));
        assert_eq!(
            shared.preparation.helper_wakes.load(Ordering::Acquire),
            before,
            "a helper was woken for the one step a waited worker was"
        );
        window.close();
    }

    /// A set alive already is never born again by a task: a track that stops playing brings back
    /// the screen of loading, whose set lives (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 5). Fault planted: a
    /// task posted at every change of the tracks.
    #[test]
    fn a_living_set_asks_no_birth() {
        let scheduler = started(InPlayMode::FreeThreads);
        let shared = &scheduler.shared;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        window.set_tracks_playing(true);
        let in_play = &shared.preparation.sets[HelperSet::InPlay.rank()];
        assert!(crate::participant::until(|| in_play.alive() > 0));
        window.set_tracks_playing(false);
        assert_eq!(
            shared.preparation.births_posted.load(Ordering::Acquire),
            1,
            "a birth was asked for a set alive"
        );
        window.close();
    }

    /// Without a worker of service, no task of birth is posted — a frame worker would run it —:
    /// the ask is kept (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 5). Fault planted: the task posted all the
    /// same.
    #[test]
    fn no_birth_is_posted_without_a_worker_of_service() {
        let mut config = crate::SchedulerConfig::for_tests(1, 0);
        config.preparation.in_play_mode = InPlayMode::FreeThreads;
        let scheduler = started_as(&config);
        let shared = &scheduler.shared;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        window.set_tracks_playing(true);
        assert_eq!(shared.preparation.births_posted.load(Ordering::Acquire), 0);
        assert!(shared.preparation.birth_due());
        window.close();
    }

    /// A birth refused — the reserve full — is kept and posted again at the close of the next
    /// run of a frame band: the set of play is born (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 5 point 5). Fault
    /// planted: the refusal forgotten, the set never born before the next opening.
    #[test]
    fn a_refused_birth_is_posted_at_the_end_of_the_next_run() {
        let scheduler = started(InPlayMode::FreeThreads);
        let shared = &scheduler.shared;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        shared
            .preparation
            .refuse_births
            .store(true, Ordering::Release);
        window.set_tracks_playing(true);
        assert!(shared.preparation.birth_due());
        shared
            .preparation
            .refuse_births
            .store(false, Ordering::Release);
        scheduler.open_frame_run();
        scheduler.close_frame_run();
        let in_play = &shared.preparation.sets[HelperSet::InPlay.rank()];
        assert!(crate::participant::until(|| in_play.alive() > 0));
        assert!(!shared.preparation.birth_due());
        window.close();
    }

    /// `task.preparation.status` says where the mode of play comes from: the default of the
    /// platform, or a setting a source wrote (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 8, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` round 4 M4).
    /// Fault planted: the mode said without its source, `platform_default` given whatever wrote it.
    #[test]
    fn the_status_says_the_source_of_the_mode_of_play() {
        let scheduler = started(InPlayMode::Off);
        let status = crate::commands::preparation_of(&scheduler);
        assert_eq!(status.in_play_mode_source, "platform_default");
        let mut config = crate::SchedulerConfig::for_tests(1, 1);
        config.preparation.in_play_mode_written = true;
        let written = started_as(&config);
        let status = crate::commands::preparation_of(&written);
        assert_eq!(status.in_play_mode_source, "setting");
    }

    /// The states of the group of control a helper of play met are said by
    /// `task.preparation.status`: not delegated, failed, domain controllers (`blocked_idle_policy_is_said`).
    /// Fault planted: a refusal of the group of control kept silent, the status saying `not_asked`.
    #[test]
    fn blocked_idle_policy_is_said() {
        let scheduler = started(InPlayMode::Off);
        for (state, name) in [
            (priority::CgroupState::NotDelegated, "not_delegated"),
            (priority::CgroupState::Failed, "failed"),
            (
                priority::CgroupState::DomainControllers,
                "domain_controllers",
            ),
        ] {
            scheduler
                .shared
                .preparation
                .cgroup
                .store(state.byte(), Ordering::Release);
            assert_eq!(
                crate::commands::preparation_of(&scheduler).cgroup_idle,
                name
            );
        }
    }

    /// A track that plays makes the set of play born on a thread of service, never on the
    /// calling thread — the conductor's (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, round 4 M5). Fault planted before it: the
    /// set was born on the caller.
    #[test]
    fn a_playing_track_makes_its_helpers_off_the_caller() {
        let scheduler = started(InPlayMode::FreeThreads);
        let shared = &scheduler.shared;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let caller = std::thread::current().id();
        window.set_tracks_playing(true);
        let in_play = &shared.preparation.sets[HelperSet::InPlay.rank()];
        assert!(crate::participant::until(|| in_play.alive() > 0));
        // One birth on the caller: the set of the screen of loading, at the opening.
        let on_caller = t3dd_base::sync::MutexThroughPoison::locked(&shared.preparation.born_on)
            .iter()
            .filter(|thread| **thread == caller)
            .count();
        assert_eq!(
            on_caller, 1,
            "the set of play was born on the calling thread"
        );
        window.close();
    }

    /// `P` counts the hardware threads permitted, on a machine without a quota.
    #[test]
    fn hardware_threads_count_the_permitted_units() {
        let topology = t3dd_topology::test_support::one_level_machine(4);
        assert_eq!(hardware_threads_permitted(&topology), 4);
    }
}
