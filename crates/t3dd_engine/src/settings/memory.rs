//! The settings `memory.*` (docs/design/core.md §9, amendments 24 and 25): declared here for
//! `t3dd_alloc`, which cannot see the registry, each default and each bound named by the
//! constant of the crate that reads it, a bound the crate neither reads nor checks written
//! once here (amendment 24 point 26 (a)). One set per domain; the closed choices are ours,
//! turned into the types of `t3dd_alloc` when the values are handed over.

use core::time::Duration;
use t3dd_settings::fact_names::{DEVICE_CLASS, MEMORY_ALLOWED_BYTES, MEMORY_PAGE_BYTES, OS};

use t3dd_alloc::rules::{
    self, BUDGET_BYTES_LOWEST, DEFAULT_ARENA_INITIAL_PAGES, DEFAULT_DIRECT_MIN_FLOOR_BYTES,
    DEFAULT_DIRECT_MIN_PAGES, DEFAULT_NUDGE_DELAY_MARGIN_MS, DEFAULT_POOL_DEFAULT_BLOCK_PAGES,
    DEFAULT_PRESSURE_AVAILABLE_CRITICAL_CAP_BYTES, DEFAULT_PRESSURE_AVAILABLE_CRITICAL_FRACTION,
    DEFAULT_PRESSURE_AVAILABLE_WARNING_CAP_BYTES, DEFAULT_PRESSURE_AVAILABLE_WARNING_FRACTION,
};
use t3dd_alloc::settings as alloc;
use t3dd_alloc::{
    AllocatorChoice, ArenaRetention, DeviceClass, DirectMinBytes, FALLBACK_PAGE_BYTES, HugePages,
    MemoryRuleFacts, MemorySettingsValues, PoolLayout, PoolOverflow, Prefault,
    PressureSettingRefused, PressureThresholds, ReleaseOn, TrimOnPressure, TrimScope,
    check_pressure_values,
};
use t3dd_base::{GIB, KIB, MIB, NanoDuration};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{
    CombinationError, FactView, SettingChoice, SettingSetDecl, SettingSetValue, SettingType,
    SettingValue, Settings,
};

/// Setting bound (memory.budget_bytes): 2⁴⁸ bytes, past any memory a process is given; that
/// of `memory.unread_total_bytes`, `memory.pool.max_bytes`, `memory.budget.class_cap_bytes`,
/// `memory.pressure.available_warning_bytes`, `memory.pressure.available_critical_bytes` and
/// `history.max_total_bytes` too. No crate reads it, so it is written once, here.
pub const MEMORY_BYTES_HIGHEST: u64 = 1 << 48;
/// Setting bound (memory.pressure.available_warning_fraction): a share of 1/1 024 of the
/// allowed memory, the smallest.
pub const WARNING_FRACTION_LOWEST: f64 = 1.0 / 1024.0;
/// Setting bound (memory.pressure.available_warning_fraction): half of the allowed memory,
/// the largest share; the largest of `memory.pressure.available_critical_fraction` too.
pub const AVAILABLE_FRACTION_HIGHEST: f64 = 1.0 / 2.0;
/// Setting bound (memory.pressure.available_critical_fraction): 1/4 096, the smallest.
pub const CRITICAL_FRACTION_LOWEST: f64 = 1.0 / 4096.0;
/// Setting bound (memory.pressure.available_warning_cap_bytes): 16 MiB, the lowest ceiling.
pub const WARNING_CAP_LOWEST: u64 = 16 * MIB;
/// Setting bound (memory.pressure.available_critical_cap_bytes): 4 MiB, the lowest ceiling.
pub const CRITICAL_CAP_LOWEST: u64 = 4 * MIB;
/// Setting bound (memory.pressure.available_warning_cap_bytes): 64 GiB, the highest ceiling;
/// that of `memory.pressure.available_critical_cap_bytes` too.
pub const AVAILABLE_CAP_HIGHEST: u64 = 64 * GIB;
/// Setting bound (memory.arena.high_water_window_s): a tenth of a second, the shortest window.
pub const HIGH_WATER_WINDOW_S_LOWEST: f64 = 0.1;
/// Setting bound (memory.arena.high_water_window_s): an hour, the longest window.
pub const HIGH_WATER_WINDOW_S_HIGHEST: f64 = 3600.0;
/// Setting bound (memory.arena.initial_pages): 4 096 pages, the most pages of a first chunk;
/// the most of a block of `memory.pool.default_block_pages` too.
pub const PAGES_HIGHEST: u32 = 4096;
/// Setting bound (memory.arena.initial_pages): one page, the least of a first chunk; the least
/// of `memory.pool.default_block_pages` and `memory.block.direct_min_pages` too.
pub const PAGES_LOWEST: u32 = 1;
/// Setting bound (memory.block.direct_min_pages): 65 536 pages.
pub const DIRECT_MIN_PAGES_HIGHEST: u32 = 65_536;
/// Setting bound (memory.arena.initial_bytes): 1 GiB, the largest; that of
/// `memory.block.direct_min_floor_bytes`, `memory.block.direct_min_bytes` and
/// `memory.release.nudge_bytes` too.
pub const BLOCK_BYTES_HIGHEST: u64 = GIB;
/// Setting bound (memory.pool.default_block_bytes): 16 MiB, the largest block of a pool.
pub const POOL_BLOCK_BYTES_HIGHEST: u64 = 16 * MIB;
/// Setting bound (memory.pool.min_slots_per_block): 65 536 slots.
pub const MIN_SLOTS_HIGHEST: u32 = 65_536;
/// Setting bound (memory.pool.min_slots_per_block): one slot, the least a block holds.
pub const MIN_SLOTS_LOWEST: u32 = 1;
/// Setting bound (memory.release.nudge_bytes): 1 MiB, the smallest nudge.
pub const NUDGE_BYTES_LOWEST: u64 = MIB;
/// Setting bound (memory.allocator.purge_delay_ms): a minute; the most of
/// `memory.release.nudge_delay_ms` and `memory.release.nudge_delay_margin_ms` too.
pub const DELAY_MS_HIGHEST: u32 = 60_000;
/// Setting bound (memory.allocator.purge_delay_ms): none, at once; the least of
/// `memory.release.nudge_delay_ms` and `memory.release.nudge_delay_margin_ms` too.
pub const DELAY_MS_LOWEST: u32 = 0;
/// Setting bound (memory.pool.max_bytes): one byte, the least a pool may hold.
pub const POOL_BYTES_LOWEST: u64 = 1;
/// Setting bound (memory.pressure.available_warning_bytes): none, a threshold met only when no
/// byte is left available; the least of `memory.pressure.available_critical_bytes` too.
pub const AVAILABLE_BYTES_LOWEST: u64 = 0;
/// Setting bound (memory.pressure.poll_interval_ms): 0, which turns the reading of the pressure
/// off.
pub const PRESSURE_READING_OFF: u32 = 0;
/// Setting bound (memory.block.direct_min_floor_bytes): 4 KiB, the smallest floor.
pub const DIRECT_FLOOR_LOWEST: u64 = 4 * KIB;

// ----- the closed choices -----------------------------------------------------------------

/// What an arena keeps after its stage (`memory.arena.retention`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.retention_choice")]
pub enum RetentionChoice {
    /// The arena keeps its largest chunk; it shrinks only on a trim request.
    #[default]
    Keep,
    /// It also shrinks by itself to its recent high-water mark at the end of a window.
    HighWater,
}

impl RetentionChoice {
    /// The choice of `t3dd_alloc`.
    const fn of(retention: ArenaRetention) -> Self {
        match retention {
            ArenaRetention::Keep => Self::Keep,
            ArenaRetention::HighWater => Self::HighWater,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn retention(self) -> ArenaRetention {
        match self {
            Self::Keep => ArenaRetention::Keep,
            Self::HighWater => ArenaRetention::HighWater,
        }
    }
}

/// What a pool does when it is full (`memory.pool.default_overflow`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.overflow_choice")]
pub enum OverflowChoice {
    /// The insertion is refused.
    Refuse,
    /// The pool grows and the overflow is counted.
    #[default]
    GrowAndReport,
}

impl OverflowChoice {
    /// The choice of `t3dd_alloc`.
    const fn of(overflow: PoolOverflow) -> Self {
        match overflow {
            PoolOverflow::Refuse => Self::Refuse,
            PoolOverflow::GrowAndReport => Self::GrowAndReport,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn overflow(self) -> PoolOverflow {
        match self {
            Self::Refuse => PoolOverflow::Refuse,
            Self::GrowAndReport => PoolOverflow::GrowAndReport,
        }
    }
}

/// How a pool lays its slots out (`memory.pool.layout`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.layout_choice")]
pub enum LayoutChoice {
    /// Blocks that grow without moving an object.
    #[default]
    Blocks,
    /// One flat run, its capacity fixed at load.
    Flat,
}

impl LayoutChoice {
    /// The choice of `t3dd_alloc`.
    const fn of(layout: PoolLayout) -> Self {
        match layout {
            PoolLayout::Blocks => Self::Blocks,
            PoolLayout::Flat => Self::Flat,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn layout(self) -> PoolLayout {
        match self {
            Self::Blocks => PoolLayout::Blocks,
            Self::Flat => PoolLayout::Flat,
        }
    }
}

/// From which pressure the caches are trimmed (`memory.trim.on_pressure`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.trim_from_choice")]
pub enum TrimFromChoice {
    /// Never.
    Never,
    /// From the warning level.
    #[default]
    Warning,
    /// At the critical level only.
    Critical,
}

impl TrimFromChoice {
    /// The choice of `t3dd_alloc`.
    const fn of(from: TrimOnPressure) -> Self {
        match from {
            TrimOnPressure::Never => Self::Never,
            TrimOnPressure::Warning => Self::Warning,
            TrimOnPressure::Critical => Self::Critical,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn on_pressure(self) -> TrimOnPressure {
        match self {
            Self::Never => TrimOnPressure::Never,
            Self::Warning => TrimOnPressure::Warning,
            Self::Critical => TrimOnPressure::Critical,
        }
    }
}

/// What a trim set off by pressure gives back (`memory.trim.scope_on_pressure`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.trim_scope_choice")]
pub enum TrimScopeChoice {
    /// The arenas.
    Arenas,
    /// The pools.
    Pools,
    /// The direct buffers.
    Buffers,
    /// All three.
    #[default]
    All,
}

impl TrimScopeChoice {
    /// The choice of `t3dd_alloc`; a scope the setting does not offer reads as `all`.
    const fn of(scope: TrimScope) -> Self {
        match scope {
            TrimScope::Arenas => Self::Arenas,
            TrimScope::Pools => Self::Pools,
            TrimScope::Buffers => Self::Buffers,
            TrimScope::All | TrimScope::Allocator => Self::All,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn scope(self) -> TrimScope {
        match self {
            Self::Arenas => TrimScope::Arenas,
            Self::Pools => TrimScope::Pools,
            Self::Buffers => TrimScope::Buffers,
            Self::All => TrimScope::All,
        }
    }
}

/// When the allocator is asked to give its memory back (`memory.release.on`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.release_choice")]
pub enum ReleaseChoice {
    /// Nothing is forced.
    #[default]
    Never,
    /// With every trim.
    Trim,
    /// With every trim, and when the loop goes to rest.
    TrimAndRest,
}

impl ReleaseChoice {
    /// The choice of `t3dd_alloc`.
    const fn of(release: ReleaseOn) -> Self {
        match release {
            ReleaseOn::Never => Self::Never,
            ReleaseOn::Trim => Self::Trim,
            ReleaseOn::TrimAndRest => Self::TrimAndRest,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn release(self) -> ReleaseOn {
        match self {
            Self::Never => ReleaseOn::Never,
            Self::Trim => ReleaseOn::Trim,
            Self::TrimAndRest => ReleaseOn::TrimAndRest,
        }
    }
}

/// What is written once at load by the thread that will use it (`memory.prefault`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.prefault_choice")]
pub enum PrefaultChoice {
    /// Nothing.
    Off,
    /// The first chunk of each arena.
    Arenas,
    /// The arenas, the first blocks of the pools and the direct buffers.
    #[default]
    ArenasAndPools,
}

impl PrefaultChoice {
    /// The choice of `t3dd_alloc`.
    const fn of(prefault: Prefault) -> Self {
        match prefault {
            Prefault::Off => Self::Off,
            Prefault::Arenas => Self::Arenas,
            Prefault::ArenasAndPools => Self::ArenasAndPools,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn prefault(self) -> Prefault {
        match self {
            Self::Off => Prefault::Off,
            Self::Arenas => Prefault::Arenas,
            Self::ArenasAndPools => Prefault::ArenasAndPools,
        }
    }
}

/// Whether huge pages are asked for (`memory.huge_pages`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.huge_pages_choice")]
pub enum HugePagesChoice {
    /// No.
    #[default]
    Off,
    /// Yes, where the system has them.
    On,
}

impl HugePagesChoice {
    /// The choice of `t3dd_alloc`.
    const fn of(huge: HugePages) -> Self {
        match huge {
            HugePages::Off => Self::Off,
            HugePages::On => Self::On,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn huge_pages(self) -> HugePages {
        match self {
            Self::Off => HugePages::Off,
            Self::On => HugePages::On,
        }
    }
}

/// The global allocator chosen at build time (`memory.allocator`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "memory.allocator_choice")]
pub enum AllocatorSetting {
    /// The system's on phones and tablets, mimalloc 3 elsewhere.
    #[default]
    Auto,
    /// Mimalloc 3.
    Mimalloc,
    /// Mimalloc 2.
    MimallocV2,
    /// The system's allocator.
    System,
}

impl AllocatorSetting {
    /// The choice of `t3dd_alloc`.
    const fn of(choice: AllocatorChoice) -> Self {
        match choice {
            AllocatorChoice::Auto => Self::Auto,
            AllocatorChoice::Mimalloc => Self::Mimalloc,
            AllocatorChoice::MimallocV2 => Self::MimallocV2,
            AllocatorChoice::System => Self::System,
        }
    }

    /// As `t3dd_alloc` takes it.
    const fn choice(self) -> AllocatorChoice {
        match self {
            Self::Auto => AllocatorChoice::Auto,
            Self::Mimalloc => AllocatorChoice::Mimalloc,
            Self::MimallocV2 => AllocatorChoice::MimallocV2,
            Self::System => AllocatorChoice::System,
        }
    }
}

// ----- the rules ---------------------------------------------------------------------------

/// The page the facts give, or the most cautious page where they give none.
fn page_of(view: &FactView<'_>) -> u32 {
    view.unsigned(MEMORY_PAGE_BYTES)
        .and_then(|page| u32::try_from(page).ok())
        .unwrap_or(FALLBACK_PAGE_BYTES)
}

/// A setting a rule reads, as a whole number; `None` where the view gives none.
pub(crate) fn whole(view: &FactView<'_>, name: &str) -> Option<u64> {
    view.setting(name).and_then(SettingValue::as_unsigned)
}

/// A setting a rule reads, as a real.
pub(crate) fn real(view: &FactView<'_>, name: &str) -> Option<f64> {
    view.setting(name).and_then(SettingValue::as_float)
}

/// A whole number of 32 bits a rule reads, or `fallback`.
pub(crate) fn whole_32(view: &FactView<'_>, name: &str, fallback: u32) -> u32 {
    whole(view, name)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(fallback)
}

/// `memory.arena.initial_bytes`: `memory.arena.initial_pages` pages read.
fn arena_initial_bytes(view: &FactView<'_>) -> SettingValue {
    let pages = whole_32(
        view,
        "memory.arena.initial_pages",
        DEFAULT_ARENA_INITIAL_PAGES,
    );
    SettingValue::Unsigned(rules::arena_initial_rule(page_of(view), pages))
}

/// `memory.pool.default_block_bytes`: `memory.pool.default_block_pages` pages read.
fn pool_block_bytes(view: &FactView<'_>) -> SettingValue {
    let pages = whole_32(
        view,
        "memory.pool.default_block_pages",
        DEFAULT_POOL_DEFAULT_BLOCK_PAGES,
    );
    SettingValue::Unsigned(rules::pool_block_rule(page_of(view), pages))
}

/// `memory.pool.max_bytes`: the memory budget.
fn pool_max_bytes(view: &FactView<'_>) -> SettingValue {
    let budget = whole(view, "memory.budget_bytes").unwrap_or(BUDGET_BYTES_LOWEST);
    SettingValue::Unsigned(rules::pool_max_rule(budget))
}

/// `memory.release.nudge_delay_ms`: the purge delay plus its margin.
fn nudge_delay_ms(view: &FactView<'_>) -> SettingValue {
    let purge = whole_32(
        view,
        "memory.allocator.purge_delay_ms",
        alloc::DEFAULT_ALLOCATOR_PURGE_DELAY_MS,
    );
    let margin = whole_32(
        view,
        "memory.release.nudge_delay_margin_ms",
        DEFAULT_NUDGE_DELAY_MARGIN_MS,
    );
    SettingValue::Unsigned(u64::from(rules::nudge_delay_rule(purge, margin)))
}

/// The memory the process may use, as the facts give it; the lowest budget where they give
/// none (the start refuses a host whose fact is missing or under it, before any rule runs).
pub(crate) fn allowed_of(view: &FactView<'_>) -> u64 {
    view.unsigned(MEMORY_ALLOWED_BYTES)
        .unwrap_or(BUDGET_BYTES_LOWEST)
}

/// `memory.pressure.available_warning_bytes`: the smaller of its ceiling and its share.
fn warning_bytes(view: &FactView<'_>) -> SettingValue {
    let fraction = real(view, "memory.pressure.available_warning_fraction")
        .unwrap_or(DEFAULT_PRESSURE_AVAILABLE_WARNING_FRACTION);
    let cap = whole(view, "memory.pressure.available_warning_cap_bytes")
        .unwrap_or(DEFAULT_PRESSURE_AVAILABLE_WARNING_CAP_BYTES);
    SettingValue::Unsigned(rules::pressure_warning_rule(
        allowed_of(view),
        fraction,
        cap,
    ))
}

/// `memory.pressure.available_critical_bytes`: the smaller of its ceiling and its share.
fn critical_bytes(view: &FactView<'_>) -> SettingValue {
    let fraction = real(view, "memory.pressure.available_critical_fraction")
        .unwrap_or(DEFAULT_PRESSURE_AVAILABLE_CRITICAL_FRACTION);
    let cap = whole(view, "memory.pressure.available_critical_cap_bytes")
        .unwrap_or(DEFAULT_PRESSURE_AVAILABLE_CRITICAL_CAP_BYTES);
    SettingValue::Unsigned(rules::pressure_critical_rule(
        allowed_of(view),
        fraction,
        cap,
    ))
}

/// `memory.block.direct_min_bytes`: the larger of its floor and its pages read.
fn direct_min_bytes(view: &FactView<'_>) -> SettingValue {
    let pages = whole_32(
        view,
        "memory.block.direct_min_pages",
        DEFAULT_DIRECT_MIN_PAGES,
    );
    let floor = whole(view, "memory.block.direct_min_floor_bytes")
        .unwrap_or(DEFAULT_DIRECT_MIN_FLOOR_BYTES);
    match rules::direct_block_rule(page_of(view), pages, floor) {
        DirectMinBytes::Bytes(bytes) => SettingValue::Unsigned(bytes),
        DirectMinBytes::Never => SettingValue::Empty,
    }
}

/// `memory.prefault`: by the rule on the system the fact `os` names, its one source; a fact
/// absent names no system.
fn prefault(view: &FactView<'_>) -> SettingValue {
    let os = view.text(OS).unwrap_or_default();
    PrefaultChoice::of(rules::prefault_rule(os)).to_value()
}

/// The class of the device the facts give; `None` where they give none.
fn class_of(view: &FactView<'_>) -> Option<DeviceClass> {
    view.text(DEVICE_CLASS)
        .and_then(|text| DeviceClass::parse(text).ok())
}

/// `memory.budget.class_cap_bytes`: the cap of the class of the device; none where the facts
/// give no class.
fn class_cap(view: &FactView<'_>) -> SettingValue {
    match class_of(view).and_then(rules::class_cap_rule) {
        Some(cap) => SettingValue::Unsigned(cap),
        None => SettingValue::Empty,
    }
}

/// `memory.budget_bytes`: the smaller of the allowed memory and the cap of its class.
fn budget_bytes(view: &FactView<'_>) -> SettingValue {
    let cap = whole(view, "memory.budget.class_cap_bytes");
    SettingValue::Unsigned(rules::memory_budget_rule(allowed_of(view), cap))
}

/// A whole number of seconds as a real, exactly: a default that holds in 32 bits, checked when
/// the engine is compiled.
const fn seconds(whole_seconds: u64) -> f64 {
    assert!(whole_seconds <= u32::MAX as u64);
    whole_seconds as f64
}

/// A duration in seconds as nanoseconds, saturating past what a duration holds.
fn nanos_of_seconds(seconds: f64) -> NanoDuration {
    let nanos =
        Duration::try_from_secs_f64(seconds).map_or(u128::MAX, |duration| duration.as_nanos());
    NanoDuration(u64::try_from(nanos).unwrap_or(u64::MAX))
}

/// Setting default (memory.arena.high_water_window_s): the window of `t3dd_alloc`, as a real,
/// computed when the engine is compiled.
pub const HIGH_WATER_WINDOW_S_DEFAULT: f64 = seconds(alloc::DEFAULT_ARENA_HIGH_WATER_WINDOW_S);

// ----- the sets ----------------------------------------------------------------------------

/// The settings `memory.arena.*`: the task arenas of the workers.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.arena_settings", version = 1, default)]
#[settings(domain = "memory.arena", group = none)]
pub struct MemoryArenaSettings {
    /// The first chunk of a task arena: `initial_pages` pages read.
    #[reflect(range(FALLBACK_PAGE_BYTES..=BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(arena_initial_bytes,
                                reads = ["memory.page_bytes", "memory.arena.initial_pages"]),
              origin = "fact: memory.page_bytes: the arena grows by itself afterwards, the start only spares its first growths",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("arenas"), reason = "an arena takes its first chunk when its worker is made"))]
    pub initial_bytes: u64,

    /// The pages of the first chunk of a task arena: the factor of its rule. The size it gives
    /// on the page read stops at the bounds of `memory.arena.initial_bytes`.
    #[reflect(range(PAGES_LOWEST..=PAGES_HIGHEST), unit = "count(pages)")]
    #[setting(default = DEFAULT_ARENA_INITIAL_PAGES, machine = none,
              origin = "to_measure: bench/alloc-frame, the arenas in a steady state on p1-simulation",
              sources = "project", writer = author,
              takes_effect = reload(resource("arenas"), reason = "an arena takes its first chunk when its worker is made"))]
    pub initial_pages: u32,

    /// What an arena keeps after its stage.
    #[setting(default = RetentionChoice::of(alloc::DEFAULT_ARENA_RETENTION), machine = none,
              origin = "reasoning: nothing shrinks unless asked",
              sources = "project, session", writer = author)]
    pub retention: RetentionChoice,

    /// The window of the high-water mark an arena shrinks to.
    #[reflect(range(HIGH_WATER_WINDOW_S_LOWEST..=HIGH_WATER_WINDOW_S_HIGHEST), unit = "s")]
    #[setting(default = HIGH_WATER_WINDOW_S_DEFAULT, machine = none,
              origin = "reasoning: long enough to cover the peaks of a scene that alternates",
              sources = "project, session", writer = author)]
    pub high_water_window_s: f64,
}

/// The settings `memory.pool.*`: the pools of the modules, for a pool without values of its
/// own.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.pool_settings", version = 1, default)]
#[settings(domain = "memory.pool", group = none, check = pool_valid)]
pub struct MemoryPoolSettings {
    /// What a full pool does.
    #[setting(default = OverflowChoice::of(alloc::DEFAULT_POOL_OVERFLOW), machine = none,
              origin = "reasoning: an overflow shows in the counts and the journal without breaking the game, and moves nothing",
              sources = "project, session", writer = author)]
    pub default_overflow: OverflowChoice,

    /// How a pool lays its slots out; `flat` asks `default_overflow = refuse`. One value for
    /// every pool for now: the pools come with the modules, which give this setting
    /// its key, one value per pool.
    #[setting(default = LayoutChoice::of(alloc::DEFAULT_POOL_LAYOUT), machine = none,
              origin = "measure: bench/resultats/P1/prep-memoire.json (Q-C2: blocks grow without a peak)",
              sources = "project", writer = author,
              takes_effect = reload(resource("pools"), reason = "a pool is laid out when it is made"))]
    pub layout: LayoutChoice,

    /// The block of a pool: `default_block_pages` pages read.
    #[reflect(range(FALLBACK_PAGE_BYTES..=POOL_BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(pool_block_bytes,
                                reads = ["memory.page_bytes", "memory.pool.default_block_pages"]),
              origin = "fact: memory.page_bytes",
              sources = "project", writer = author,
              takes_effect = reload(resource("pools"), reason = "a pool takes its blocks when it is made"))]
    pub default_block_bytes: u64,

    /// The pages of a block of a pool: the factor of its rule. The size it gives on the page
    /// read stops at the bounds of `memory.pool.default_block_bytes`.
    #[reflect(range(PAGES_LOWEST..=PAGES_HIGHEST), unit = "count(pages)")]
    #[setting(default = DEFAULT_POOL_DEFAULT_BLOCK_PAGES, machine = none,
              origin = "to_measure: bench/alloc-frame, blocks of 1, 4 and 16 pages",
              sources = "project", writer = author,
              takes_effect = reload(resource("pools"), reason = "a pool takes its blocks when it is made"))]
    pub default_block_pages: u32,

    /// The fewest slots of a block.
    #[reflect(range(MIN_SLOTS_LOWEST..=MIN_SLOTS_HIGHEST), unit = "count(slots)")]
    #[setting(default = alloc::DEFAULT_POOL_MIN_SLOTS_PER_BLOCK, machine = none,
              origin = "reasoning: under it, a block serves only a few insertions and the table of blocks grows almost as fast as the pool",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("pools"), reason = "a pool takes its blocks when it is made"))]
    pub min_slots_per_block: u32,

    /// The most bytes of a pool: the memory budget. One value for every pool for now: the pools
    /// come with the modules, which give this setting its key, one value per pool.
    #[reflect(range(POOL_BYTES_LOWEST..=MEMORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(pool_max_bytes, reads = ["memory.budget_bytes"]),
              origin = "reasoning: no cap in the code; past it the process would be past what it may use",
              sources = "project, session", writer = author)]
    pub max_bytes: u64,
}

/// `memory.pool.layout = flat` asks `refuse`, and a pool holds at least its first block.
fn pool_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let layout = set.read(MemoryPoolSettings::LAYOUT.field);
    let overflow = set.read(MemoryPoolSettings::DEFAULT_OVERFLOW.field);
    if layout == LayoutChoice::Flat.to_value() && overflow != OverflowChoice::Refuse.to_value() {
        return Err(CombinationError {
            settings: &["memory.pool.layout", "memory.pool.default_overflow"],
            reason: "a flat pool cannot grow: set memory.pool.default_overflow to refuse",
        });
    }
    let block = set
        .read(MemoryPoolSettings::DEFAULT_BLOCK_BYTES.field)
        .as_unsigned();
    let most = set.read(MemoryPoolSettings::MAX_BYTES.field).as_unsigned();
    if let (Some(block), Some(most)) = (block, most)
        && most < block
    {
        return Err(CombinationError {
            settings: &["memory.pool.max_bytes", "memory.pool.default_block_bytes"],
            reason: "a pool holds at least its first block",
        });
    }
    Ok(())
}

/// The settings `memory.trim.*`: what pressure sets off.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.trim_settings", version = 1, default)]
#[settings(domain = "memory.trim", group = none)]
pub struct MemoryTrimSettings {
    /// From which pressure the caches are trimmed.
    #[setting(default = TrimFromChoice::of(alloc::DEFAULT_TRIM_ON_PRESSURE), machine = none,
              origin = "reasoning: give back before the system's critical alert",
              sources = "project, user, session", writer = author)]
    pub on_pressure: TrimFromChoice,

    /// What a trim set off by pressure gives back.
    #[setting(default = TrimScopeChoice::of(alloc::DEFAULT_TRIM_SCOPE_ON_PRESSURE),
              machine = none,
              origin = "reasoning: under pressure, what the engine keeps above its recent high-water mark costs the least to give back",
              sources = "project, session", writer = author)]
    pub scope_on_pressure: TrimScopeChoice,
}

/// The settings `memory.release.*`: giving the allocator's memory back to the system.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.release_settings", version = 1, default)]
#[settings(domain = "memory.release", group = none)]
pub struct MemoryReleaseSettings {
    /// When the allocator is asked to give its memory back.
    #[setting(default = ReleaseChoice::of(alloc::DEFAULT_RELEASE_ON), machine = none,
              origin = "reasoning: nothing is forced until a way of giving the memory back is chosen by its measure",
              sources = "project, session", writer = author)]
    pub on: ReleaseChoice,

    /// The block the nudge takes and gives back.
    #[reflect(range(NUDGE_BYTES_LOWEST..=BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = alloc::DEFAULT_RELEASE_NUDGE_BYTES, machine = none,
              origin = "reasoning: far above the size classes of the allocator, so that the block takes and gives back pages of its own",
              sources = "project, session", writer = author)]
    pub nudge_bytes: u64,

    /// The delay of the nudge: the purge delay plus its margin.
    #[reflect(range(DELAY_MS_LOWEST..=DELAY_MS_HIGHEST), unit = "ms")]
    #[setting(default = derived(nudge_delay_ms,
                                reads = ["memory.allocator.purge_delay_ms",
                                         "memory.release.nudge_delay_margin_ms"]),
              origin = "reasoning: the purge leaves only once its delay has passed",
              sources = "project, session", writer = author)]
    pub nudge_delay_ms: u32,

    /// What the delay of the nudge adds to the purge delay.
    #[reflect(range(DELAY_MS_LOWEST..=DELAY_MS_HIGHEST), unit = "ms")]
    #[setting(default = DEFAULT_NUDGE_DELAY_MARGIN_MS, machine = none,
              origin = "to_measure: complement 2 of prep-memoire",
              sources = "project", writer = author)]
    pub nudge_delay_margin_ms: u32,
}

/// The settings `memory.allocator.*`: the global allocator, set before the launch.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.allocator_settings", version = 1, default)]
#[settings(domain = "memory.allocator", group = none)]
pub struct MemoryAllocatorSettings {
    /// The purge delay of the allocator, posed by what launches the process.
    #[reflect(range(DELAY_MS_LOWEST..=DELAY_MS_HIGHEST), unit = "ms")]
    #[setting(default = alloc::DEFAULT_ALLOCATOR_PURGE_DELAY_MS, machine = none,
              origin = "reasoning: the purge delay of mimalloc 3 itself",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the allocator reads it when the process starts"))]
    pub purge_delay_ms: u32,
}

/// The settings `memory.pressure.*`: the reading of the pressure and its thresholds.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.pressure_settings", version = 1, default)]
#[settings(domain = "memory.pressure", group = none, check = pressure_valid)]
pub struct MemoryPressureSettings {
    /// The interval of the reading of the pressure; 0 turns it off.
    #[reflect(range(PRESSURE_READING_OFF..=alloc::PRESSURE_POLL_INTERVAL_MS_HIGHEST), unit = "ms")]
    #[setting(default = alloc::DEFAULT_PRESSURE_POLL_INTERVAL_MS, machine = none,
              origin = "measure: bench/resultats/P1/prep-memoire.json (Q-D2: a reading costs 1.66 us)",
              sources = "project, session", writer = author)]
    pub poll_interval_ms: u32,

    /// The longest interval at rest.
    #[reflect(range(alloc::PRESSURE_POLL_INTERVAL_MS_LOWEST..=alloc::PRESSURE_IDLE_POLL_MAX_MS_HIGHEST),
              unit = "ms")]
    #[setting(default = alloc::DEFAULT_PRESSURE_IDLE_POLL_MAX_MS, machine = none,
              origin = "reasoning: at rest the engine allocates nothing, the ceiling only delays the trimming of stable caches",
              sources = "project, session", writer = author)]
    pub idle_poll_max_ms: u32,

    /// How much the interval grows at each reading at rest without a change.
    #[reflect(range(alloc::PRESSURE_IDLE_BACKOFF_FACTOR_LOWEST..=alloc::PRESSURE_IDLE_BACKOFF_FACTOR_HIGHEST),
              unit = "ratio")]
    #[setting(default = alloc::DEFAULT_PRESSURE_IDLE_BACKOFF_FACTOR, machine = none,
              origin = "reasoning: from one second to ten in four readings without a change",
              sources = "project, session", writer = author)]
    pub idle_backoff_factor: f64,

    /// The share of stalled time that warns (Linux).
    #[reflect(range(alloc::PSI_WARNING_PERCENT_LOWEST..=alloc::PSI_WARNING_PERCENT_HIGHEST),
              unit = "percent")]
    #[setting(default = alloc::DEFAULT_PSI_WARNING_PERCENT, machine = none,
              origin = "reasoning: the partial stall threshold of the daemon that frees memory under Android",
              sources = "project, session", writer = author)]
    pub psi_warning_percent: f64,

    /// The share of stalled time that is critical (Linux).
    #[reflect(range(alloc::PSI_CRITICAL_PERCENT_LOWEST..=alloc::PSI_CRITICAL_PERCENT_HIGHEST),
              unit = "percent")]
    #[setting(default = alloc::DEFAULT_PSI_CRITICAL_PERCENT, machine = none,
              origin = "reasoning: the full stall threshold of the same daemon",
              sources = "project, session", writer = author)]
    pub psi_critical_percent: f64,

    /// The available memory under which pressure warns (Windows; Linux without PSI). A value
    /// past the allowed memory is taken as written, neither brought back nor refused: pressure
    /// then warns as long as the available memory stays at or under it.
    #[reflect(range(AVAILABLE_BYTES_LOWEST..=MEMORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(warning_bytes,
                                reads = ["memory.allowed_bytes",
                                         "memory.pressure.available_warning_fraction",
                                         "memory.pressure.available_warning_cap_bytes"]),
              origin = "fact: memory.allowed_bytes",
              sources = "project, session", writer = author)]
    pub available_warning_bytes: u64,

    /// The available memory under which pressure is critical (Windows; Linux without PSI).
    #[reflect(range(AVAILABLE_BYTES_LOWEST..=MEMORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(critical_bytes,
                                reads = ["memory.allowed_bytes",
                                         "memory.pressure.available_critical_fraction",
                                         "memory.pressure.available_critical_cap_bytes"]),
              origin = "fact: memory.allowed_bytes",
              sources = "project, session", writer = author)]
    pub available_critical_bytes: u64,

    /// The share of the allowed memory of the warning threshold.
    #[reflect(range(WARNING_FRACTION_LOWEST..=AVAILABLE_FRACTION_HIGHEST), unit = "ratio")]
    #[setting(default = DEFAULT_PRESSURE_AVAILABLE_WARNING_FRACTION, machine = none,
              origin = "reasoning: an eighth of the allowed memory on a small machine",
              sources = "project, platform", writer = author)]
    pub available_warning_fraction: f64,

    /// The ceiling of the warning threshold.
    #[reflect(range(WARNING_CAP_LOWEST..=AVAILABLE_CAP_HIGHEST), unit = "bytes")]
    #[setting(default = DEFAULT_PRESSURE_AVAILABLE_WARNING_CAP_BYTES, machine = none,
              origin = "reasoning: the warning level of a watcher of pressure on a large machine",
              sources = "project, platform", writer = author)]
    pub available_warning_cap_bytes: u64,

    /// The share of the allowed memory of the critical threshold.
    #[reflect(range(CRITICAL_FRACTION_LOWEST..=AVAILABLE_FRACTION_HIGHEST), unit = "ratio")]
    #[setting(default = DEFAULT_PRESSURE_AVAILABLE_CRITICAL_FRACTION, machine = none,
              origin = "reasoning: a twentieth of the allowed memory on a small machine",
              sources = "project, platform", writer = author)]
    pub available_critical_fraction: f64,

    /// The ceiling of the critical threshold.
    #[reflect(range(CRITICAL_CAP_LOWEST..=AVAILABLE_CAP_HIGHEST), unit = "bytes")]
    #[setting(default = DEFAULT_PRESSURE_AVAILABLE_CRITICAL_CAP_BYTES, machine = none,
              origin = "reasoning: the critical level of the same watcher",
              sources = "project, platform", writer = author)]
    pub available_critical_cap_bytes: u64,
}

/// What the watcher of pressure takes (`check_pressure_values`, the one judge of these
/// values), on the resolved values, a rule at its value: the registry refuses at the write
/// what the watcher would refuse. Then the critical share and ceiling, which only the rules of
/// the thresholds read, are at most those of the warning.
fn pressure_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let Some(pressure) = value_as::<MemoryPressureSettings>(set) else {
        return Ok(());
    };
    check_pressure_values(
        pressure.poll_interval_ms,
        pressure.idle_poll_max_ms,
        pressure.idle_backoff_factor,
        &PressureThresholds {
            psi_warning_percent: pressure.psi_warning_percent,
            psi_critical_percent: pressure.psi_critical_percent,
            available_warning_bytes: pressure.available_warning_bytes,
            available_critical_bytes: pressure.available_critical_bytes,
        },
    )
    .map_err(|refused| pressure_refusal(&refused))?;
    if pressure.available_critical_fraction > pressure.available_warning_fraction {
        return Err(CombinationError {
            settings: &[
                "memory.pressure.available_critical_fraction",
                "memory.pressure.available_warning_fraction",
            ],
            reason: "the critical share is at most the share of the warning",
        });
    }
    if pressure.available_critical_cap_bytes > pressure.available_warning_cap_bytes {
        return Err(CombinationError {
            settings: &[
                "memory.pressure.available_critical_cap_bytes",
                "memory.pressure.available_warning_cap_bytes",
            ],
            reason: "the critical ceiling is at most the ceiling of the warning",
        });
    }
    Ok(())
}

/// The combination the registry refuses for a value the watcher of pressure refuses: the
/// setting refused with the one its bound reads, and why.
fn pressure_refusal(refused: &PressureSettingRefused) -> CombinationError {
    let (settings, reason): (&'static [&'static str], &'static str) = match refused.setting {
        "memory.pressure.poll_interval_ms" => (
            &["memory.pressure.poll_interval_ms"],
            "the interval of the reading of the pressure is 0, which turns it off, or at least its least interval",
        ),
        "memory.pressure.idle_poll_max_ms" => (
            &[
                "memory.pressure.idle_poll_max_ms",
                "memory.pressure.poll_interval_ms",
            ],
            "the longest interval at rest is at least the interval of the reading",
        ),
        "memory.pressure.available_critical_bytes" => (
            &[
                "memory.pressure.available_critical_bytes",
                "memory.pressure.available_warning_bytes",
            ],
            "the critical threshold is at most the threshold of the warning",
        ),
        "memory.pressure.idle_backoff_factor" => (
            &["memory.pressure.idle_backoff_factor"],
            "the backoff factor is within its range",
        ),
        "memory.pressure.psi_warning_percent" => (
            &["memory.pressure.psi_warning_percent"],
            "the share of stalled time that warns is within its range",
        ),
        "memory.pressure.psi_critical_percent" => (
            &["memory.pressure.psi_critical_percent"],
            "the critical share of stalled time is within its range",
        ),
        // A setting the watcher names that this list does not: every one it reads.
        _ => (
            &[
                "memory.pressure.poll_interval_ms",
                "memory.pressure.idle_poll_max_ms",
                "memory.pressure.idle_backoff_factor",
                "memory.pressure.psi_warning_percent",
                "memory.pressure.psi_critical_percent",
                "memory.pressure.available_warning_bytes",
                "memory.pressure.available_critical_bytes",
            ],
            "a value the watcher of pressure refuses",
        ),
    };
    CombinationError { settings, reason }
}

/// The settings `memory.block.*`: the buffers taken straight from the system.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.block_settings", version = 1, default)]
#[settings(domain = "memory.block", group = none)]
pub struct MemoryBlockSettings {
    /// From which size a buffer of plain values is taken straight from the system; empty:
    /// never.
    #[reflect(range(FALLBACK_PAGE_BYTES..=BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(direct_min_bytes,
                                reads = ["memory.page_bytes", "memory.block.direct_min_pages",
                                         "memory.block.direct_min_floor_bytes"]),
              origin = "to_measure: B3 of core.md §6.7",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("direct_buffers"), reason = "a buffer is placed when it is made"))]
    pub direct_min_bytes: Option<u64>,

    /// The pages of the rule of `direct_min_bytes`. The size they give on the page read stops
    /// at the bounds of `memory.block.direct_min_bytes`.
    #[reflect(range(PAGES_LOWEST..=DIRECT_MIN_PAGES_HIGHEST), unit = "count(pages)")]
    #[setting(default = DEFAULT_DIRECT_MIN_PAGES, machine = none,
              origin = "to_measure: B3 of core.md §6.7",
              sources = "project", writer = author,
              takes_effect = reload(resource("direct_buffers"), reason = "a buffer is placed when it is made"))]
    pub direct_min_pages: u32,

    /// The floor of the rule of `direct_min_bytes`.
    #[reflect(range(DIRECT_FLOOR_LOWEST..=BLOCK_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = DEFAULT_DIRECT_MIN_FLOOR_BYTES, machine = none,
              origin = "reasoning: under it, one call to the system per buffer costs more than it gives back",
              sources = "project", writer = author,
              takes_effect = reload(resource("direct_buffers"), reason = "a buffer is placed when it is made"))]
    pub direct_min_floor_bytes: u64,
}

/// The settings `memory.budget.*`: the cap of the class of the device.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.budget_settings", version = 1, default)]
#[settings(domain = "memory.budget", group = none)]
pub struct MemoryBudgetSettings {
    /// The cap of the memory budget on this class of device; empty: no cap. One value, derived
    /// from the class read, for now: a default per class needs a default per key, and
    /// the modules give this setting its key, one value per class of device. A cap past the
    /// allowed memory is taken as written, neither brought back nor refused, and changes
    /// nothing: the budget takes the smaller of the two.
    #[reflect(range(BUDGET_BYTES_LOWEST..=MEMORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(class_cap, reads = ["device.class"]),
              origin = "fact: device.class: a phone or a browser stops the largest process first",
              sources = "project, platform", writer = author)]
    pub class_cap_bytes: Option<u64>,
}

/// The settings `memory.*` of their own domain: the prefault, the huge pages, the budget, the
/// physical memory taken when it is not read, and the allocator chosen at build time.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "memory.settings", version = 1, default)]
#[settings(domain = "memory", group = none)]
pub struct MemorySettings {
    /// What is written once at load by the thread that will use it.
    #[setting(default = derived(prefault, reads = ["os"]),
              origin = "to_measure: B2 of core.md §6.7, platform by platform",
              sources = "project, platform, session", writer = author,
              takes_effect = reload(resource("arenas"), reason = "an arena and a pool are written when they are made"))]
    pub prefault: PrefaultChoice,

    /// Whether huge pages are asked for. A change takes effect when the host starts again, on
    /// every system.
    #[setting(default = HugePagesChoice::of(alloc::DEFAULT_HUGE_PAGES), machine = none,
              origin = "reasoning: off by decision of the maintainer (DEC-154)",
              sources = "project, platform", writer = author,
              takes_effect = reload(host, reason = "the large pages are posed before the launch"))]
    pub huge_pages: HugePagesChoice,

    /// The memory budget: the smaller of the allowed memory and the cap of the class. A value
    /// past the allowed memory is taken as written, neither brought back nor refused: the
    /// ceiling of a pool (`memory.pool.max_bytes`) follows it.
    #[reflect(range(BUDGET_BYTES_LOWEST..=MEMORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = derived(budget_bytes,
                                reads = ["memory.allowed_bytes", "memory.budget.class_cap_bytes"]),
              origin = "fact: memory.allowed_bytes",
              sources = "project, platform, session", writer = author)]
    pub budget_bytes: u64,

    /// The physical memory the rules read where the fact is not read.
    #[reflect(range(BUDGET_BYTES_LOWEST..=MEMORY_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = alloc::DEFAULT_UNREAD_TOTAL_BYTES, machine = none,
              origin = "reasoning: the small end of the smallest machines the engine is designed for, so that no rule per gibibyte overcommits",
              sources = "project, platform, session", writer = author,
              takes_effect = reload(host, reason = "the facts of memory are read when the host starts"))]
    pub unread_total_bytes: u64,

    /// The global allocator of the build.
    #[setting(default = AllocatorSetting::of(alloc::DEFAULT_ALLOCATOR), machine = none,
              origin = "reasoning: the memory protections of the phones (DEC-153)",
              writer = author,
              takes_effect = build(reason = "the global allocator is chosen when the program is built"))]
    pub allocator: AllocatorSetting,
}

/// Every set `memory.*`, in the order the facade inscribes them.
pub const MEMORY_SETS: &[&SettingSetDecl] = &[
    MemoryArenaSettings::DECL,
    MemoryPoolSettings::DECL,
    MemoryTrimSettings::DECL,
    MemoryReleaseSettings::DECL,
    MemoryAllocatorSettings::DECL,
    MemoryPressureSettings::DECL,
    MemoryBlockSettings::DECL,
    MemoryBudgetSettings::DECL,
    MemorySettings::DECL,
];

/// The resolved values of every set `memory.*`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MemorySets {
    /// `memory.arena.*`.
    pub arena: MemoryArenaSettings,
    /// `memory.pool.*`.
    pub pool: MemoryPoolSettings,
    /// `memory.trim.*`.
    pub trim: MemoryTrimSettings,
    /// `memory.release.*`.
    pub release: MemoryReleaseSettings,
    /// `memory.allocator.*`.
    pub allocator: MemoryAllocatorSettings,
    /// `memory.pressure.*`.
    pub pressure: MemoryPressureSettings,
    /// `memory.block.*`.
    pub block: MemoryBlockSettings,
    /// `memory.budget.*`.
    pub budget: MemoryBudgetSettings,
    /// `memory.*`.
    pub memory: MemorySettings,
}

impl MemorySets {
    /// The plain values `t3dd_alloc` takes, on the facts `facts`.
    pub fn values(&self, facts: &MemoryRuleFacts) -> MemorySettingsValues {
        MemorySettingsValues {
            facts: *facts,
            arena_initial_bytes: self.arena.initial_bytes,
            arena_retention: self.arena_retention(),
            arena_high_water_window: self.arena_window(),
            pool_default_overflow: self.pool.default_overflow.overflow(),
            pool_layout: self.pool.layout.layout(),
            pool_default_block_bytes: self.pool.default_block_bytes,
            pool_min_slots_per_block: self.pool.min_slots_per_block,
            pool_max_bytes: self.pool.max_bytes,
            trim_on_pressure: self.trim.on_pressure.on_pressure(),
            trim_scope_on_pressure: self.trim.scope_on_pressure.scope(),
            release_on: self.release.on.release(),
            allocator_purge_delay_ms: self.allocator.purge_delay_ms,
            release_nudge_bytes: self.release.nudge_bytes,
            release_nudge_delay_ms: self.release.nudge_delay_ms,
            pressure_poll_interval_ms: self.pressure.poll_interval_ms,
            pressure_idle_poll_max_ms: self.pressure.idle_poll_max_ms,
            pressure_idle_backoff_factor: self.pressure.idle_backoff_factor,
            pressure_psi_warning_percent: self.pressure.psi_warning_percent,
            pressure_psi_critical_percent: self.pressure.psi_critical_percent,
            pressure_available_warning_bytes: self.pressure.available_warning_bytes,
            pressure_available_critical_bytes: self.pressure.available_critical_bytes,
            direct_min_bytes: self
                .block
                .direct_min_bytes
                .map_or(DirectMinBytes::Never, DirectMinBytes::Bytes),
            prefault: self.memory.prefault.prefault(),
            huge_pages: self.memory.huge_pages.huge_pages(),
            budget_class_cap_bytes: self.budget.class_cap_bytes,
            budget_bytes: self.memory.budget_bytes,
            allocator: self.memory.allocator.choice(),
            unread_total_bytes: self.memory.unread_total_bytes,
        }
    }

    /// The window of the arenas these values give, for the scheduler.
    pub fn arena_window(&self) -> NanoDuration {
        nanos_of_seconds(self.arena.high_water_window_s)
    }

    /// The retention of the arenas, for the scheduler.
    pub fn arena_retention(&self) -> ArenaRetention {
        self.arena.retention.retention()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The facts of a machine of the tests.
    fn facts() -> MemoryRuleFacts {
        MemoryRuleFacts {
            page_bytes: FALLBACK_PAGE_BYTES,
            allowed_bytes: 8 * GIB,
            device_class: DeviceClass::Desktop,
            os: "linux",
        }
    }

    #[test]
    fn declared_defaults_are_those_of_the_crate() {
        // Every default the declaration names is the one `t3dd_alloc` gives without a
        // registry, rules and fixed values alike, but those that read the facts.
        let mut sets = MemorySets::default();
        let defaults = MemorySettingsValues::with_rules(&facts());
        // The derived values on the machine of the test, as the registry would resolve them.
        sets.arena.initial_bytes = defaults.arena_initial_bytes;
        sets.pool.default_block_bytes = defaults.pool_default_block_bytes;
        sets.pool.max_bytes = defaults.pool_max_bytes;
        sets.pressure.available_warning_bytes = defaults.pressure_available_warning_bytes;
        sets.pressure.available_critical_bytes = defaults.pressure_available_critical_bytes;
        sets.block.direct_min_bytes = match defaults.direct_min_bytes {
            DirectMinBytes::Bytes(bytes) => Some(bytes),
            DirectMinBytes::Never => None,
        };
        sets.memory.budget_bytes = defaults.budget_bytes;
        sets.memory.prefault = PrefaultChoice::of(defaults.prefault);
        sets.budget.class_cap_bytes = defaults.budget_class_cap_bytes;
        assert_eq!(sets.values(&facts()), defaults);
        let window = Duration::from_nanos(sets.arena_window().0).as_secs_f64();
        assert_eq!(window, sets.arena.high_water_window_s);
    }

    #[test]
    fn a_flat_pool_needs_refuse() {
        let mut pool = MemoryPoolSettings {
            layout: LayoutChoice::Flat,
            ..MemoryPoolSettings::default()
        };
        assert!(pool_valid(&pool).is_err());
        pool.default_overflow = OverflowChoice::Refuse;
        assert!(pool_valid(&pool).is_ok());
        pool.max_bytes = pool.default_block_bytes - 1;
        assert!(pool_valid(&pool).is_err());
    }

    /// Each refusal names the setting in cause first: those the watcher refuses, by its own
    /// judge, and the shares and ceilings only the rules read.
    #[test]
    fn pressure_thresholds_hold_together() {
        let default = MemoryPressureSettings::default;
        let first = |pressure: &MemoryPressureSettings| {
            pressure_valid(pressure).map_err(|refused| refused.settings.first().copied())
        };
        assert_eq!(first(&default()), Ok(()));
        let off = MemoryPressureSettings {
            poll_interval_ms: PRESSURE_READING_OFF,
            ..default()
        };
        assert_eq!(first(&off), Ok(()));
        let cases = [
            (
                MemoryPressureSettings {
                    idle_poll_max_ms: default().poll_interval_ms - 1,
                    ..default()
                },
                "memory.pressure.idle_poll_max_ms",
            ),
            (
                MemoryPressureSettings {
                    poll_interval_ms: alloc::PRESSURE_POLL_INTERVAL_MS_LOWEST - 1,
                    ..default()
                },
                "memory.pressure.poll_interval_ms",
            ),
            (
                MemoryPressureSettings {
                    psi_critical_percent: alloc::PSI_CRITICAL_PERCENT_HIGHEST * 2.0,
                    ..default()
                },
                "memory.pressure.psi_critical_percent",
            ),
            (
                MemoryPressureSettings {
                    available_critical_bytes: default().available_warning_bytes + 1,
                    ..default()
                },
                "memory.pressure.available_critical_bytes",
            ),
            (
                MemoryPressureSettings {
                    available_critical_fraction: default().available_warning_fraction * 2.0,
                    ..default()
                },
                "memory.pressure.available_critical_fraction",
            ),
            (
                MemoryPressureSettings {
                    available_critical_cap_bytes: default().available_warning_cap_bytes + 1,
                    ..default()
                },
                "memory.pressure.available_critical_cap_bytes",
            ),
        ];
        for (pressure, setting) in cases {
            assert_eq!(first(&pressure), Err(Some(setting)), "{pressure:?}");
        }
    }
}
