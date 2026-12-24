//! The values of the memory settings, as plain values.
//!
//! The settings themselves (`memory.*`) are declared by the facade, which owns the settings
//! of the crates of layer 0: their names, bounds, scopes and the moment each takes effect.
//! This crate gives what the declaration needs, written once: the default of each setting
//! whose value does not depend on the machine (a constant `Setting default (<key>):`), the
//! rule of each one that does and the defaults of its factors (`crate::rules`), and the
//! plain values that the facade hands back, here and to the owners of pools and arenas.
//! The values arrive checked by the registry: none is brought back within its bounds here.
//! Changing an option measured later is a change of value, never a rewrite.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use t3dd_base::{GIB, MIB, NS_PER_SECOND, NanoDuration};

use crate::allocator::AllocatorChoice;
use crate::budget::DeviceClass;
use crate::pool::{PoolLayout, PoolOverflow};
use crate::rules;
use crate::trim::TrimScope;

/// Setting default (memory.arena.retention): nothing shrinks unless asked.
pub const DEFAULT_ARENA_RETENTION: ArenaRetention = ArenaRetention::Keep;
/// Setting default (memory.arena.high_water_window_s): 10 s, long enough to cover the peaks
/// of a scene that alternates. A duration of play, not a budget.
pub const DEFAULT_ARENA_HIGH_WATER_WINDOW_S: u64 = 10;
/// `DEFAULT_ARENA_HIGH_WATER_WINDOW_S`, in nanoseconds.
const DEFAULT_ARENA_HIGH_WATER_WINDOW: NanoDuration =
    NanoDuration(DEFAULT_ARENA_HIGH_WATER_WINDOW_S.saturating_mul(NS_PER_SECOND));
/// Setting default (memory.pool.default_overflow): an overflow shows (in the counts and the
/// log) without breaking the game, and moves nothing.
pub const DEFAULT_POOL_OVERFLOW: PoolOverflow = PoolOverflow::GrowAndReport;
/// Setting default (memory.pool.layout): blocks, the only layout that grows without moving
/// an object and gives a free block back; `flat` reads faster in a small hot pool whose size
/// its owner knows at load, chosen pool by pool.
pub const DEFAULT_POOL_LAYOUT: PoolLayout = PoolLayout::Blocks;
/// Setting default (memory.pool.min_slots_per_block): under 16, a block serves only a few
/// insertions and the table of blocks grows almost as fast as the pool.
pub const DEFAULT_POOL_MIN_SLOTS_PER_BLOCK: u32 = 16;
/// Setting default (memory.trim.on_pressure): give back before the system's critical alert.
pub const DEFAULT_TRIM_ON_PRESSURE: TrimOnPressure = TrimOnPressure::Warning;
/// Setting default (memory.trim.scope_on_pressure): under pressure, what the engine keeps
/// above its recent high-water mark costs the least to give back.
pub const DEFAULT_TRIM_SCOPE_ON_PRESSURE: TrimScope = TrimScope::All;
/// Setting default (memory.release.on): nothing is forced until a way of giving the
/// allocator's memory back to the system is chosen by its measure.
pub const DEFAULT_RELEASE_ON: ReleaseOn = ReleaseOn::Never;
/// Setting default (memory.allocator.purge_delay_ms): 1000 ms, the purge delay of mimalloc 3
/// itself.
pub const DEFAULT_ALLOCATOR_PURGE_DELAY_MS: u32 = 1000;
/// Setting default (memory.release.nudge_bytes): 64 MiB, far above the size classes of the
/// allocator, so that the block takes and gives back pages of its own.
pub const DEFAULT_RELEASE_NUDGE_BYTES: u64 = 64 * MIB;
/// Setting default (memory.pressure.poll_interval_ms): 1000 ms; a reading costs about 1.7 µs,
/// and once a second takes a negligible share of a core. A reaction delay, not a frame
/// budget.
pub const DEFAULT_PRESSURE_POLL_INTERVAL_MS: u32 = 1000;
/// Setting default (memory.pressure.idle_poll_max_ms): 10 s; at rest the engine allocates
/// nothing and its caches do not grow, so the ceiling only delays the trimming of stable
/// caches.
pub const DEFAULT_PRESSURE_IDLE_POLL_MAX_MS: u32 = 10_000;
/// Setting default (memory.pressure.idle_backoff_factor): twice, from 1 s to 10 s in four
/// readings without a change.
pub const DEFAULT_PRESSURE_IDLE_BACKOFF_FACTOR: f64 = 2.0;
/// Setting default (memory.pressure.psi_warning_percent): (Linux) 7 %, the partial stall
/// threshold of the daemon that frees memory under Android, 70 ms per second.
pub const DEFAULT_PSI_WARNING_PERCENT: f64 = 7.0;
/// Setting default (memory.pressure.psi_critical_percent): (Linux) 70 %, its full stall
/// threshold, 700 ms per second.
pub const DEFAULT_PSI_CRITICAL_PERCENT: f64 = 70.0;
/// Setting bound (memory.pressure.poll_interval_ms): 50 ms, the shortest interval of a
/// reading that is on (0 turns the reading off), which the pressure watcher refuses under.
pub const PRESSURE_POLL_INTERVAL_MS_LOWEST: u32 = 50;
/// Setting bound (memory.pressure.poll_interval_ms): 60 s, the longest interval.
pub const PRESSURE_POLL_INTERVAL_MS_HIGHEST: u32 = 60_000;
/// Setting bound (memory.pressure.idle_poll_max_ms): 600 s, the longest interval at rest;
/// the shortest is `memory.pressure.poll_interval_ms`.
pub const PRESSURE_IDLE_POLL_MAX_MS_HIGHEST: u32 = 600_000;
/// Setting bound (memory.pressure.idle_backoff_factor): 1, an interval that stays the same at
/// rest; under it, the interval would shrink at each reading.
pub const PRESSURE_IDLE_BACKOFF_FACTOR_LOWEST: f64 = 1.0;
/// Setting bound (memory.pressure.idle_backoff_factor): 16, the largest growth of the
/// interval at one reading.
pub const PRESSURE_IDLE_BACKOFF_FACTOR_HIGHEST: f64 = 16.0;
/// Setting bound (memory.pressure.psi_warning_percent): 0.1 %, the smallest share of time.
pub const PSI_WARNING_PERCENT_LOWEST: f64 = 0.1;
/// Setting bound (memory.pressure.psi_warning_percent): 100 %, the whole time.
pub const PSI_WARNING_PERCENT_HIGHEST: f64 = 100.0;
/// Setting bound (memory.pressure.psi_critical_percent): 0.1 %, the smallest share of time.
pub const PSI_CRITICAL_PERCENT_LOWEST: f64 = 0.1;
/// Setting bound (memory.pressure.psi_critical_percent): 100 %, the whole time.
pub const PSI_CRITICAL_PERCENT_HIGHEST: f64 = 100.0;
/// Setting default (memory.huge_pages): off, by decision; refused with its reason where the
/// system has none.
pub const DEFAULT_HUGE_PAGES: HugePages = HugePages::Off;
/// Setting default (memory.allocator): the system's allocator on phones and tablets,
/// mimalloc 3 elsewhere.
pub const DEFAULT_ALLOCATOR: AllocatorChoice = AllocatorChoice::Auto;
/// Setting default (memory.unread_total_bytes): 2 GiB, the physical memory the rules read
/// when the fact `memory.total_bytes` is absent: the small end of the smallest machines the
/// engine is designed for, so that no rule "per GiB" overcommits.
pub const DEFAULT_UNREAD_TOTAL_BYTES: u64 = 2 * GIB;

t3dd_base::define_choice_table! {
    /// What an arena keeps after its stage (`memory.arena.retention`).
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum ArenaRetention {
        /// `keep`: the arena keeps its largest chunk; it shrinks only on a trim request.
        Keep,
        /// `high_water`: the arena also shrinks by itself, to its recent high-water mark, when
        /// a window of `memory.arena.high_water_window_s` ends.
        HighWater,
    }
    read docs
}

impl ArenaRetention {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::HighWater => "high_water",
        }
    }
}

t3dd_base::define_choice_table! {
    /// From which pressure level the caches are trimmed (`memory.trim.on_pressure`).
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum TrimOnPressure {
        /// `never`.
        Never,
        /// `warning`: from the warning level.
        Warning,
        /// `critical`: at the critical level only.
        Critical,
    }
    read byte docs
}

impl TrimOnPressure {
    /// Whether the pressure `level` sets off a trim.
    fn set_off_by(self, level: crate::pressure::MemoryPressure) -> bool {
        use crate::pressure::MemoryPressure;
        match self {
            Self::Never => false,
            Self::Warning => level >= MemoryPressure::Warning,
            Self::Critical => level >= MemoryPressure::Critical,
        }
    }

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

t3dd_base::define_choice_table! {
    /// When the global allocator is asked to give its memory back to the system
    /// (`memory.release.on`), through the release nudge.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum ReleaseOn {
        /// `never`: nothing is forced; the scope `allocator` of a trim is refused.
        Never,
        /// `trim`: the scope `allocator` joins every trim, asked or set off by pressure.
        Trim,
        /// `trim_and_rest`: also when the loop goes to rest.
        TrimAndRest,
    }
    read docs
}

impl ReleaseOn {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Trim => "trim",
            Self::TrimAndRest => "trim_and_rest",
        }
    }

    /// Whether the allocator's memory is also given back when the loop goes to rest.
    pub const fn at_rest(self) -> bool {
        matches!(self, Self::TrimAndRest)
    }
}

t3dd_base::define_choice_table! {
    /// What is written once at load by the thread that will use it (`memory.prefault`). Its
    /// `Default` is the choice of every system the rule does not turn off (`prefault_rule`): the
    /// value a set of settings holds before the rule of its system is read.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
    pub enum Prefault {
        /// `off`.
        Off,
        /// `arenas`: each worker writes its arena's first chunk.
        Arenas,
        /// `arenas_and_pools`: arenas, the first blocks of pools and the direct buffers.
        #[default]
        ArenasAndPools,
    }
    read byte docs
}

impl Prefault {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Arenas => "arenas",
            Self::ArenasAndPools => "arenas_and_pools",
        }
    }

    /// Whether arenas are written at creation.
    pub const fn covers_arenas(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Whether pools and direct buffers are written at creation.
    pub const fn covers_pools(self) -> bool {
        matches!(self, Self::ArenasAndPools)
    }
}

t3dd_base::define_choice_table! {
    /// Whether huge pages are asked for (`memory.huge_pages`).
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum HugePages {
        /// `off`.
        Off,
        /// `on`: on Linux, advice on the direct buffers; on Windows, the large pages of the
        /// allocator, set by what launches the process, for its own memory (a direct buffer is
        /// refused with its reason); refused with its reason elsewhere.
        On,
    }
    read docs
}

impl HugePages {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
        }
    }
}

/// From which size a `DirectBuffer` is taken straight from the system
/// (`memory.block.direct_min_bytes`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DirectMinBytes {
    /// From this many bytes; smaller buffers live in the global allocator.
    Bytes(u64),
    /// `never`: every direct buffer lives in the global allocator.
    Never,
}

impl DirectMinBytes {
    /// Whether a buffer of `bytes` is taken straight from the system.
    pub const fn takes_from_system(self, bytes: u64) -> bool {
        match self {
            Self::Bytes(min) => bytes >= min,
            Self::Never => false,
        }
    }
}

/// The facts the memory rules read: the page, the allowed memory, the class of the device,
/// the system. Read at start (`read_machine_memory_facts`) or given (tests, facts set by
/// hand).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MemoryRuleFacts {
    /// `memory.page_bytes`.
    pub page_bytes: u32,
    /// `memory.allowed_bytes`.
    pub allowed_bytes: u64,
    /// `device.class`.
    pub device_class: DeviceClass,
    /// `os`, as `std::env::consts::OS` writes it (`macos`, `linux`, `windows`…).
    pub os: &'static str,
}

/// The values of the memory settings that this crate reads, as the facade hands them over,
/// checked by the registry. `with_rules` gives every default: the fixed ones and the rules
/// on the facts, with the defaults of their factors.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MemorySettingsValues {
    /// The facts the rules below were computed from.
    pub facts: MemoryRuleFacts,
    /// `memory.arena.initial_bytes`: a whole number of pages.
    pub arena_initial_bytes: u64,
    /// `memory.arena.retention`.
    pub arena_retention: ArenaRetention,
    /// `memory.arena.high_water_window_s`, in nanoseconds.
    pub arena_high_water_window: NanoDuration,
    /// `memory.pool.default_overflow`.
    pub pool_default_overflow: PoolOverflow,
    /// `memory.pool.layout`, the layout of a pool without a value of its own; each owner of
    /// a pool builds its `PoolSizing` from these values.
    pub pool_layout: PoolLayout,
    /// `memory.pool.default_block_bytes`.
    pub pool_default_block_bytes: u64,
    /// `memory.pool.min_slots_per_block`.
    pub pool_min_slots_per_block: u32,
    /// `memory.pool.max_bytes`, the default for a pool without a value of its own.
    pub pool_max_bytes: u64,
    /// `memory.trim.on_pressure`.
    pub trim_on_pressure: TrimOnPressure,
    /// `memory.trim.scope_on_pressure`.
    pub trim_scope_on_pressure: TrimScope,
    /// `memory.release.on`.
    pub release_on: ReleaseOn,
    /// `memory.allocator.purge_delay_ms`: set before launch by what starts the process;
    /// read here to time the nudge.
    pub allocator_purge_delay_ms: u32,
    /// `memory.release.nudge_bytes`.
    pub release_nudge_bytes: u64,
    /// `memory.release.nudge_delay_ms`.
    pub release_nudge_delay_ms: u32,
    /// `memory.pressure.poll_interval_ms`; 0 turns the reading off.
    pub pressure_poll_interval_ms: u32,
    /// `memory.pressure.idle_poll_max_ms`.
    pub pressure_idle_poll_max_ms: u32,
    /// `memory.pressure.idle_backoff_factor`.
    pub pressure_idle_backoff_factor: f64,
    /// `memory.pressure.psi_warning_percent`.
    pub pressure_psi_warning_percent: f64,
    /// `memory.pressure.psi_critical_percent`.
    pub pressure_psi_critical_percent: f64,
    /// `memory.pressure.available_warning_bytes`.
    pub pressure_available_warning_bytes: u64,
    /// `memory.pressure.available_critical_bytes`.
    pub pressure_available_critical_bytes: u64,
    /// `memory.block.direct_min_bytes`.
    pub direct_min_bytes: DirectMinBytes,
    /// `memory.prefault`.
    pub prefault: Prefault,
    /// `memory.huge_pages`.
    pub huge_pages: HugePages,
    /// `memory.budget.class_cap_bytes` for the class of the device; `None`, no cap.
    pub budget_class_cap_bytes: Option<u64>,
    /// `memory.budget_bytes`.
    pub budget_bytes: u64,
    /// `memory.allocator`: chosen at build time; read here to say which one runs.
    pub allocator: AllocatorChoice,
    /// `memory.unread_total_bytes`: the physical memory taken in place of the fact
    /// `memory.total_bytes` when it is absent, by the pressure watcher that re-reads the
    /// allowed memory.
    pub unread_total_bytes: u64,
}

impl MemorySettingsValues {
    /// Every default: the fixed values, and the rules on `facts` with the defaults of
    /// their factors.
    pub fn with_rules(facts: &MemoryRuleFacts) -> Self {
        let class_cap = rules::class_cap_rule(facts.device_class);
        let budget = rules::memory_budget_rule(facts.allowed_bytes, class_cap);
        Self {
            facts: *facts,
            arena_initial_bytes: rules::arena_initial_rule(
                facts.page_bytes,
                rules::DEFAULT_ARENA_INITIAL_PAGES,
            ),
            arena_retention: DEFAULT_ARENA_RETENTION,
            arena_high_water_window: DEFAULT_ARENA_HIGH_WATER_WINDOW,
            pool_default_overflow: DEFAULT_POOL_OVERFLOW,
            pool_layout: DEFAULT_POOL_LAYOUT,
            pool_default_block_bytes: rules::pool_block_rule(
                facts.page_bytes,
                rules::DEFAULT_POOL_DEFAULT_BLOCK_PAGES,
            ),
            pool_min_slots_per_block: DEFAULT_POOL_MIN_SLOTS_PER_BLOCK,
            pool_max_bytes: rules::pool_max_rule(budget),
            trim_on_pressure: DEFAULT_TRIM_ON_PRESSURE,
            trim_scope_on_pressure: DEFAULT_TRIM_SCOPE_ON_PRESSURE,
            release_on: DEFAULT_RELEASE_ON,
            allocator_purge_delay_ms: DEFAULT_ALLOCATOR_PURGE_DELAY_MS,
            release_nudge_bytes: DEFAULT_RELEASE_NUDGE_BYTES,
            release_nudge_delay_ms: rules::nudge_delay_rule(
                DEFAULT_ALLOCATOR_PURGE_DELAY_MS,
                rules::DEFAULT_NUDGE_DELAY_MARGIN_MS,
            ),
            pressure_poll_interval_ms: DEFAULT_PRESSURE_POLL_INTERVAL_MS,
            pressure_idle_poll_max_ms: DEFAULT_PRESSURE_IDLE_POLL_MAX_MS,
            pressure_idle_backoff_factor: DEFAULT_PRESSURE_IDLE_BACKOFF_FACTOR,
            pressure_psi_warning_percent: DEFAULT_PSI_WARNING_PERCENT,
            pressure_psi_critical_percent: DEFAULT_PSI_CRITICAL_PERCENT,
            pressure_available_warning_bytes: rules::pressure_warning_rule(
                facts.allowed_bytes,
                rules::DEFAULT_PRESSURE_AVAILABLE_WARNING_FRACTION,
                rules::DEFAULT_PRESSURE_AVAILABLE_WARNING_CAP_BYTES,
            ),
            pressure_available_critical_bytes: rules::pressure_critical_rule(
                facts.allowed_bytes,
                rules::DEFAULT_PRESSURE_AVAILABLE_CRITICAL_FRACTION,
                rules::DEFAULT_PRESSURE_AVAILABLE_CRITICAL_CAP_BYTES,
            ),
            direct_min_bytes: rules::direct_block_rule(
                facts.page_bytes,
                rules::DEFAULT_DIRECT_MIN_PAGES,
                rules::DEFAULT_DIRECT_MIN_FLOOR_BYTES,
            ),
            prefault: rules::prefault_rule(facts.os),
            huge_pages: DEFAULT_HUGE_PAGES,
            budget_class_cap_bytes: class_cap,
            budget_bytes: budget,
            allocator: DEFAULT_ALLOCATOR,
            unread_total_bytes: DEFAULT_UNREAD_TOTAL_BYTES,
        }
    }

    /// The trim the pressure `level` sets off with these values, if any.
    pub fn trim_for_pressure(&self, level: crate::pressure::MemoryPressure) -> Option<TrimScope> {
        self.trim_on_pressure
            .set_off_by(level)
            .then_some(self.trim_scope_on_pressure)
    }

    /// Whether a trim of `scope` is followed by the release nudge of the global allocator:
    /// the scope `allocator` asks it; and, while `memory.release.on` is not `never`, every
    /// trim gives it, asked or set off by pressure. The pressure path and the facade read
    /// it after each trim; a nudge that `memory.release.on` or the target refuses is still
    /// refused by `AllocatorRelease::request`.
    pub fn nudge_after(&self, scope: TrimScope) -> bool {
        scope.covers_allocator() || !matches!(self.release_on, ReleaseOn::Never)
    }

    /// The delay of the release nudge.
    pub fn release_nudge_delay(&self) -> NanoDuration {
        NanoDuration::from_millis(u64::from(self.release_nudge_delay_ms))
    }
}

/// What an arena does at the end of its stages, from `memory.arena.*` and `memory.prefault`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArenaPolicy {
    /// `memory.arena.retention`.
    pub retention: ArenaRetention,
    /// `memory.arena.high_water_window_s`.
    pub high_water_window: NanoDuration,
    /// Whether the worker writes its arena's chunk at creation, and the new chunk after a
    /// shrink.
    pub prefault: bool,
    /// The page read on the machine: an arena shrinks only when it holds more than a page
    /// above its target rounded to the page.
    pub page_bytes: u32,
}

/// How a `DirectBuffer` takes its memory, from `memory.block.direct_min_bytes`,
/// `memory.huge_pages` and `memory.prefault`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DirectBufferPolicy {
    /// From which size the buffer is taken straight from the system.
    pub min_bytes: DirectMinBytes,
    /// Whether huge pages are advised on the buffer, where the system has them.
    pub huge_pages: HugePages,
    /// Whether the owner writes every page of the buffer at creation.
    pub prefault: bool,
    /// The page read on the machine, for the prefault and the alignment.
    pub page_bytes: u32,
}

/// The policies in force in the process, set by the facade from the settings
/// (`apply_memory_settings`) and read by arenas and direct buffers created afterwards.
/// Before any setting is applied, the defaults of `settings` and `rules`, on the most
/// cautious page and on this target's system.
mod in_force {
    use super::{
        ArenaRetention, AtomicBool, AtomicU8, AtomicU64, DEFAULT_ARENA_HIGH_WATER_WINDOW,
        DEFAULT_ARENA_RETENTION, DEFAULT_HUGE_PAGES, DEFAULT_TRIM_ON_PRESSURE,
        DEFAULT_TRIM_SCOPE_ON_PRESSURE, DirectMinBytes, HugePages, Prefault, rules,
    };
    use crate::machine::FALLBACK_PAGE_BYTES;

    /// `memory.arena.retention` is `high_water`.
    pub(super) static ARENA_HIGH_WATER: AtomicBool =
        AtomicBool::new(matches!(DEFAULT_ARENA_RETENTION, ArenaRetention::HighWater));
    /// `memory.arena.high_water_window_s`, in nanoseconds.
    pub(super) static ARENA_WINDOW_NS: AtomicU64 =
        AtomicU64::new(DEFAULT_ARENA_HIGH_WATER_WINDOW.0);
    /// `memory.prefault`, through `Prefault::byte`; `PREFAULT_BY_RULE` until a value is
    /// applied.
    pub(super) static PREFAULT: AtomicU8 = AtomicU8::new(PREFAULT_BY_RULE);
    /// `memory.block.direct_min_bytes`, through `direct_min_code`.
    pub(super) static DIRECT_MIN_BYTES: AtomicU64 =
        AtomicU64::new(direct_min_code(rules::direct_block_rule(
            FALLBACK_PAGE_BYTES,
            rules::DEFAULT_DIRECT_MIN_PAGES,
            rules::DEFAULT_DIRECT_MIN_FLOOR_BYTES,
        )));
    /// `memory.huge_pages` is `on`.
    pub(super) static HUGE_PAGES: AtomicBool =
        AtomicBool::new(matches!(DEFAULT_HUGE_PAGES, HugePages::On));
    /// `memory.trim.on_pressure`, by its rank.
    pub(super) static TRIM_ON_PRESSURE: AtomicU8 = AtomicU8::new(DEFAULT_TRIM_ON_PRESSURE.byte());
    /// `memory.trim.scope_on_pressure`, by its rank.
    pub(super) static TRIM_SCOPE_ON_PRESSURE: AtomicU8 =
        AtomicU8::new(DEFAULT_TRIM_SCOPE_ON_PRESSURE.byte());
    /// `memory.page_bytes`, for the policies that round to it.
    pub(super) static PAGE_BYTES: AtomicU64 = AtomicU64::new(FALLBACK_PAGE_BYTES as u64);

    /// Fixed (structure): the value of `PREFAULT` before any setting is applied, which
    /// stands for the rule on this system; a code no choice takes.
    const PREFAULT_BY_RULE: u8 = u8::MAX;

    /// Fixed (structure): the code of `DIRECT_MIN_BYTES` that stands for `never`, a number
    /// of bytes no setting reaches.
    const DIRECT_MIN_NEVER: u64 = u64::MAX;

    /// Fixed (structure): the code `Bytes(u64::MAX)` takes, kept apart from `never` one
    /// byte under it; no block reaches either.
    const DIRECT_MIN_LARGEST_BYTES: u64 = DIRECT_MIN_NEVER - 1;

    // Every rank of `Prefault` fits the byte, under `PREFAULT_BY_RULE`.
    const _: () = assert!(Prefault::ALL.len() <= PREFAULT_BY_RULE as usize);

    /// What `PREFAULT` holds, as `memory.prefault`: its byte (`Prefault::byte`), read back by
    /// `Prefault::from_byte`; the rule on this system for any other code (`PREFAULT_BY_RULE`).
    pub(super) fn prefault_from_code(code: u8) -> Prefault {
        Prefault::from_byte(code).unwrap_or_else(|| rules::prefault_rule(std::env::consts::OS))
    }

    /// `memory.block.direct_min_bytes` as `DIRECT_MIN_BYTES` holds it: `DIRECT_MIN_NEVER`
    /// stands for `never`.
    pub(super) const fn direct_min_code(min: DirectMinBytes) -> u64 {
        match min {
            DirectMinBytes::Bytes(bytes) => {
                if bytes < DIRECT_MIN_NEVER {
                    bytes
                } else {
                    DIRECT_MIN_LARGEST_BYTES
                }
            }
            DirectMinBytes::Never => DIRECT_MIN_NEVER,
        }
    }

    /// What `DIRECT_MIN_BYTES` holds, as `memory.block.direct_min_bytes`.
    pub(super) const fn direct_min_from_code(code: u64) -> DirectMinBytes {
        if code == DIRECT_MIN_NEVER {
            DirectMinBytes::Never
        } else {
            DirectMinBytes::Bytes(code)
        }
    }
}

/// Puts `values` in force for the arenas and the direct buffers created afterwards, which
/// read them at their creation. An arena that exists already takes new values through
/// `WorkerArena::set_policy`, called by the owner of its worker. The facade calls this at
/// start and from its `settings_changed`; never in a frame. The values arrive checked by the
/// registry, and are put in force as they are: none is brought back within its bounds.
pub fn apply_memory_settings(values: &MemorySettingsValues) {
    in_force::ARENA_HIGH_WATER.store(
        matches!(values.arena_retention, ArenaRetention::HighWater),
        Ordering::Relaxed,
    );
    in_force::ARENA_WINDOW_NS.store(values.arena_high_water_window.0, Ordering::Relaxed);
    in_force::PREFAULT.store(values.prefault.byte(), Ordering::Relaxed);
    in_force::DIRECT_MIN_BYTES.store(
        in_force::direct_min_code(values.direct_min_bytes),
        Ordering::Relaxed,
    );
    in_force::HUGE_PAGES.store(
        matches!(values.huge_pages, HugePages::On),
        Ordering::Relaxed,
    );
    in_force::TRIM_ON_PRESSURE.store(values.trim_on_pressure.byte(), Ordering::Relaxed);
    in_force::TRIM_SCOPE_ON_PRESSURE.store(values.trim_scope_on_pressure.byte(), Ordering::Relaxed);
    in_force::PAGE_BYTES.store(u64::from(values.facts.page_bytes), Ordering::Relaxed);
}

/// The prefault in force.
fn prefault_in_force() -> Prefault {
    in_force::prefault_from_code(in_force::PREFAULT.load(Ordering::Relaxed))
}

/// The arena policy in force.
pub fn arena_policy_in_force() -> ArenaPolicy {
    ArenaPolicy {
        retention: if in_force::ARENA_HIGH_WATER.load(Ordering::Relaxed) {
            ArenaRetention::HighWater
        } else {
            ArenaRetention::Keep
        },
        high_water_window: NanoDuration(in_force::ARENA_WINDOW_NS.load(Ordering::Relaxed)),
        prefault: prefault_in_force().covers_arenas(),
        page_bytes: page_in_force(),
    }
}

/// The trim the pressure `level` sets off with the values in force (`memory.trim.on_pressure`,
/// `memory.trim.scope_on_pressure`), if any: two relaxed reads, no lock, no allocation.
pub fn pressure_trim_in_force(level: crate::pressure::MemoryPressure) -> Option<TrimScope> {
    let on = TrimOnPressure::from_byte(in_force::TRIM_ON_PRESSURE.load(Ordering::Relaxed))?;
    let scope = TrimScope::from_byte(in_force::TRIM_SCOPE_ON_PRESSURE.load(Ordering::Relaxed))?;
    on.set_off_by(level).then_some(scope)
}

/// The page in force.
fn page_in_force() -> u32 {
    u32::try_from(in_force::PAGE_BYTES.load(Ordering::Relaxed))
        .unwrap_or(crate::machine::FALLBACK_PAGE_BYTES)
}

/// The direct buffer policy in force.
pub fn direct_buffer_policy_in_force() -> DirectBufferPolicy {
    DirectBufferPolicy {
        min_bytes: in_force::direct_min_from_code(
            in_force::DIRECT_MIN_BYTES.load(Ordering::Relaxed),
        ),
        huge_pages: if in_force::HUGE_PAGES.load(Ordering::Relaxed) {
            HugePages::On
        } else {
            HugePages::Off
        },
        prefault: prefault_in_force().covers_pools(),
        page_bytes: page_in_force(),
    }
}

/// The names of the settings and facts this crate names, which the facade declares (this crate
/// lies below the settings): its refusals cite them, and the check of the pressure names the
/// settings it refuses. The facade checks at compile time that each of its declarations of a
/// setting holds the same name, and `t3dd_settings` (`fact.rs`) checks the fact
/// `MEMORY_RETURNS_TO_SYSTEM` against its own, so that a reader here takes this constant, never
/// a copy.
pub mod names {
    /// `memory.pool.default_overflow`.
    pub const MEMORY_POOL_DEFAULT_OVERFLOW: &str = "memory.pool.default_overflow";
    /// `memory.pool.layout`.
    pub const MEMORY_POOL_LAYOUT: &str = "memory.pool.layout";
    /// `memory.pool.max_bytes`.
    pub const MEMORY_POOL_MAX_BYTES: &str = "memory.pool.max_bytes";
    /// `memory.pressure.available_critical_bytes`.
    pub const MEMORY_PRESSURE_AVAILABLE_CRITICAL_BYTES: &str =
        "memory.pressure.available_critical_bytes";
    /// `memory.pressure.available_warning_bytes`.
    pub const MEMORY_PRESSURE_AVAILABLE_WARNING_BYTES: &str =
        "memory.pressure.available_warning_bytes";
    /// `memory.pressure.idle_backoff_factor`.
    pub const MEMORY_PRESSURE_IDLE_BACKOFF_FACTOR: &str = "memory.pressure.idle_backoff_factor";
    /// `memory.pressure.idle_poll_max_ms`.
    pub const MEMORY_PRESSURE_IDLE_POLL_MAX_MS: &str = "memory.pressure.idle_poll_max_ms";
    /// `memory.pressure.poll_interval_ms`.
    pub const MEMORY_PRESSURE_POLL_INTERVAL_MS: &str = "memory.pressure.poll_interval_ms";
    /// `memory.pressure.psi_critical_percent`.
    pub const MEMORY_PRESSURE_PSI_CRITICAL_PERCENT: &str = "memory.pressure.psi_critical_percent";
    /// `memory.pressure.psi_warning_percent`.
    pub const MEMORY_PRESSURE_PSI_WARNING_PERCENT: &str = "memory.pressure.psi_warning_percent";
    /// `memory.release.on`.
    pub const MEMORY_RELEASE_ON: &str = "memory.release.on";
    /// The fact `memory.returns_to_system`.
    pub const MEMORY_RETURNS_TO_SYSTEM: &str = "memory.returns_to_system";
    /// `memory.unread_total_bytes`.
    pub const MEMORY_UNREAD_TOTAL_BYTES: &str = "memory.unread_total_bytes";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pressure::MemoryPressure;

    fn values() -> MemorySettingsValues {
        MemorySettingsValues::with_rules(&MemoryRuleFacts {
            page_bytes: 16_384,
            allowed_bytes: 96 * GIB,
            device_class: DeviceClass::Laptop,
            os: "macos",
        })
    }

    #[test]
    fn defaults_force_nothing() {
        let values = values();
        assert_eq!(values.release_on, ReleaseOn::Never);
        assert_eq!(values.allocator_purge_delay_ms, 1000);
        assert_eq!(values.release_nudge_delay_ms, 1100);
        assert_eq!(values.release_nudge_bytes, 64 * MIB);
        assert_eq!(values.huge_pages, HugePages::Off);
        assert_eq!(values.allocator, AllocatorChoice::Auto);
        assert_eq!(values.direct_min_bytes, DirectMinBytes::Bytes(2 * MIB));
        assert_eq!(values.arena_retention, ArenaRetention::Keep);
        assert_eq!(
            values.arena_high_water_window,
            NanoDuration(10 * NS_PER_SECOND)
        );
        assert_eq!(DEFAULT_POOL_LAYOUT, PoolLayout::Blocks);
        assert_eq!(values.pool_layout, PoolLayout::Blocks);
        assert_eq!(values.unread_total_bytes, 2 * GIB);
    }

    #[test]
    fn the_nudge_follows_every_trim_once_release_is_on() {
        let mut values = values();
        // `never`: only the scope `allocator` asks it (and the request is refused later).
        assert!(!values.nudge_after(TrimScope::All));
        assert!(!values.nudge_after(TrimScope::Arenas));
        assert!(values.nudge_after(TrimScope::Allocator));
        // `trim`: every trim, the pressure's included.
        values.release_on = ReleaseOn::Trim;
        let pressure_scope = values.trim_for_pressure(MemoryPressure::Warning);
        assert_eq!(pressure_scope, Some(TrimScope::All));
        assert!(pressure_scope.is_some_and(|scope| values.nudge_after(scope)));
        for scope in [TrimScope::Arenas, TrimScope::Pools, TrimScope::Buffers] {
            assert!(values.nudge_after(scope), "{scope:?}");
        }
        values.release_on = ReleaseOn::TrimAndRest;
        assert!(values.nudge_after(TrimScope::Pools));
    }

    #[test]
    fn pressure_sets_off_the_trim_it_is_set_to() {
        let mut values = values();
        assert_eq!(values.trim_for_pressure(MemoryPressure::Normal), None);
        assert_eq!(
            values.trim_for_pressure(MemoryPressure::Warning),
            Some(TrimScope::All)
        );
        values.trim_on_pressure = TrimOnPressure::Critical;
        values.trim_scope_on_pressure = TrimScope::Arenas;
        assert_eq!(values.trim_for_pressure(MemoryPressure::Warning), None);
        assert_eq!(
            values.trim_for_pressure(MemoryPressure::Critical),
            Some(TrimScope::Arenas)
        );
        values.trim_on_pressure = TrimOnPressure::Never;
        assert_eq!(values.trim_for_pressure(MemoryPressure::Critical), None);
    }

    #[test]
    fn every_choice_of_prefault_keeps_its_code() {
        // The code of each choice is its rank among them; any other code is the rule.
        for (rank, prefault) in Prefault::ALL.into_iter().enumerate() {
            let code = prefault.byte();
            assert_eq!(usize::from(code), rank, "{prefault:?}");
            assert_eq!(in_force::prefault_from_code(code), prefault, "{prefault:?}");
        }
        assert_eq!(
            in_force::prefault_from_code(u8::MAX),
            rules::prefault_rule(std::env::consts::OS)
        );
    }

    #[test]
    fn never_puts_every_direct_buffer_on_the_heap() {
        assert!(!DirectMinBytes::Never.takes_from_system(u64::MAX));
        assert!(DirectMinBytes::Bytes(4096).takes_from_system(4096));
        assert!(!DirectMinBytes::Bytes(4097).takes_from_system(4096));
    }
}
