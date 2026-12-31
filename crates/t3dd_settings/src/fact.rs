//! The facts of the machine: values read, never written by an author; what a derived default
//! reads instead of a number taken on the machine of measure (DEC-105,
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.6). The levels of cores are a list of any length, never two
//! fixed boxes.

use core::fmt;

use t3dd_base::NameKey;

use crate::value::SettingValue;

/// One level of cores, from the fastest to the slowest in `cpu.levels`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CpuLevel {
    /// The name the system gives the level.
    pub name: NameKey,
    /// The units the process may use on it: energy mode, affinity, quota.
    pub available: u32,
    /// The units of the level.
    pub max: u32,
    /// The data cache of level 1 of a core, in bytes.
    pub l1d_bytes: u64,
    /// The cache of level 2, in bytes.
    pub l2_bytes: u64,
    /// The cores that share one cache of level 2.
    pub cores_per_l2: u32,
    /// The hardware threads of each core of the level, each one a unit; 0: not said, each unit
    /// counted as a core. Each level says its own: a machine may mix levels of one and of two.
    pub threads_per_core: u32,
    /// The cores that hold the units the process may use; 0: not said, the fewest cores that
    /// hold them. A mask may leave one thread of each of four cores, or both threads of two: the
    /// units alone do not tell.
    pub available_cores: u32,
    /// The workers of the frame family the scheduler placed on this level; 0: none, or not
    /// said. Pushed by the facade from the plan of workers applied, never supposed of a machine
    /// (`001-socle-du-moteur-et-reglages/217-reglages-decision-038-les-workers-de-frame-de-chaque-niveau-de-curs.md` point 1); no rule of `task.*` reads it, so a fact
    /// pushed again where only this changes changes no value of theirs.
    pub frame_workers: u32,
}

impl CpuLevel {
    /// The units of the level the process may use: the least of those available and those of
    /// the level, a system that says more available than there are counting no more. The one
    /// test of a level in use: none when it is 0.
    #[inline]
    pub fn units_in_use(&self) -> u32 {
        self.available.min(self.max)
    }

    /// The fewest cores that hold the units the process may use.
    pub fn fewest_cores_in_use(&self) -> u32 {
        self.units_in_use().div_ceil(self.threads_per_core.max(1))
    }

    /// The cores that hold the units the process may use: those the level says, within what its
    /// units and its threads per core admit, or the fewest.
    pub fn cores_in_use(&self) -> u32 {
        let fewest = self.fewest_cores_in_use();
        self.available_cores.clamp(fewest, self.units_in_use())
    }
}

/// The value of a fact.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum FactValue {
    /// The machine does not say it: a rule that reads it takes its named fallback.
    #[default]
    Absent,
    /// A boolean.
    Bool(bool),
    /// A count, a size in bytes, a duration in nanoseconds.
    Unsigned(u64),
    /// A real number (a quota, a ratio).
    Float(f64),
    /// A name or a choice (`os`, `memory.pressure`, `device.class`), or a path.
    Text(Box<str>),
    /// The levels of cores.
    Levels(Box<[CpuLevel]>),
}

impl FactValue {
    /// Whether the machine said it.
    pub fn is_present(&self) -> bool {
        !matches!(self, Self::Absent)
    }

    /// The value as a number, when it is one: a count, a real, or the units available on
    /// every level.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            // Facts compare within the precision of a float of 64 bits: counts and sizes of
            // a machine are far below 2⁵³.
            Self::Unsigned(value) => Some(*value as f64),
            Self::Float(value) => Some(*value),
            Self::Levels(levels) => Some(f64::from(available_units(levels))),
            Self::Absent | Self::Bool(_) | Self::Text(_) => None,
        }
    }
}

impl fmt::Display for FactValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Absent => f.write_str("absent"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Unsigned(value) => write!(f, "{value}"),
            Self::Float(value) => write!(f, "{value:?}"),
            Self::Text(text) => write!(f, "{text:?}"),
            Self::Levels(levels) => {
                f.write_str("[")?;
                for (at, level) in levels.iter().enumerate() {
                    if at > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{} {}/{}", level.name, level.available, level.max)?;
                }
                f.write_str("]")
            }
        }
    }
}

/// The units available on all `levels`.
pub(crate) fn available_units(levels: &[CpuLevel]) -> u32 {
    levels
        .iter()
        .fold(0_u32, |sum, level| sum.saturating_add(level.available))
}

/// A set of facts, by name, in the order of their names.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct FactSet {
    entries: Vec<(Box<str>, FactValue)>,
}

/// The value of a fact that is not in a set.
static ABSENT: FactValue = FactValue::Absent;

impl FactSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the set, keeping the room it reserved: its names and values go, its capacity
    /// stays. A set has no generation: emptying it changes no fact of a registry.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Keeps the facts `keep` says to keep, in place and in order: nothing is allocated. What
    /// it lets go it may take out first (`core::mem::take`), to free it elsewhere. A fact it
    /// keeps keeps its name: the set is in the order of the names, which a lookup reads.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&mut Box<str>, &mut FactValue) -> bool) {
        self.entries.retain_mut(|(name, value)| keep(name, value));
    }

    /// Sets the fact `name`; an absent value is kept, and says that the fact went away.
    pub fn set(&mut self, name: &str, value: FactValue) {
        self.replace(name, value);
    }

    /// Sets the fact `name`, taking the name it is given: a new fact keeps it, without a
    /// copy. Gives the value replaced, and the name when the set held one already.
    pub(crate) fn replace_owned(
        &mut self,
        name: Box<str>,
        value: FactValue,
    ) -> (Option<FactValue>, Option<Box<str>>) {
        match self.position(&name) {
            Ok(at) => (
                self.entries
                    .get_mut(at)
                    .map(|(_, held)| core::mem::replace(held, value)),
                Some(name),
            ),
            Err(at) => {
                self.entries.insert(at, (name, value));
                (None, None)
            }
        }
    }

    /// Sets the fact `name`, and gives the value it replaced.
    pub(crate) fn replace(&mut self, name: &str, value: FactValue) -> Option<FactValue> {
        match self.position(name) {
            Ok(at) => self
                .entries
                .get_mut(at)
                .map(|(_, held)| core::mem::replace(held, value)),
            Err(at) => {
                self.entries.insert(at, (Box::from(name), value));
                None
            }
        }
    }

    /// The same, chained.
    pub fn with(mut self, name: &str, value: FactValue) -> Self {
        self.set(name, value);
        self
    }

    /// The value of `name`; absent when the set does not hold it.
    pub fn get(&self, name: &str) -> &FactValue {
        self.position(name)
            .ok()
            .and_then(|at| self.entries.get(at))
            .map_or(&ABSENT, |(_, value)| value)
    }

    /// The facts, in the order of their names.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &FactValue)> {
        self.entries.iter().map(|(name, value)| (&**name, value))
    }

    /// Takes every fact out, by name and value, keeping the capacity of the set.
    pub(crate) fn drain(&mut self) -> impl Iterator<Item = (Box<str>, FactValue)> + '_ {
        self.entries.drain(..)
    }

    /// The count of facts.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the set holds no fact.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The facts of the family `pattern` (`gpu.*`), in the order of their names: the names of a
    /// family are next to one another in the set, and its range is found by a binary search, so
    /// that reading a family costs its members, not every fact. A name that is not a family —
    /// one that does not end in `.*`, as `name_matches` reads it — gives the fact of that name,
    /// when the set holds it.
    pub fn members<'a>(&'a self, pattern: &'a str) -> FactMembers<'a> {
        let family = pattern
            .strip_suffix('*')
            .filter(|prefix| prefix.ends_with('.'));
        let (prefix, exact) = match family {
            Some(prefix) => (prefix, false),
            None => (pattern, true),
        };
        let start = self.entries.partition_point(|(held, _)| &**held < prefix);
        FactMembers {
            rest: self.entries.get(start..).unwrap_or_default().iter(),
            prefix,
            exact,
        }
    }

    fn position(&self, name: &str) -> Result<usize, usize> {
        self.entries
            .binary_search_by(|(held, _)| (**held).cmp(name))
    }
}

/// The facts of one family of a set, in the order of their names (`FactSet::members`).
#[derive(Clone, Debug)]
pub struct FactMembers<'a> {
    rest: core::slice::Iter<'a, (Box<str>, FactValue)>,
    prefix: &'a str,
    exact: bool,
}

impl<'a> Iterator for FactMembers<'a> {
    type Item = (&'a str, &'a FactValue);

    fn next(&mut self) -> Option<Self::Item> {
        let (name, value) = self.rest.next()?;
        let member = if self.exact {
            &**name == self.prefix
        } else {
            name.len() > self.prefix.len() && name.starts_with(self.prefix)
        };
        if member {
            Some((&**name, value))
        } else {
            // Past the range: nothing after it belongs to the family.
            self.rest = Default::default();
            None
        }
    }
}

/// How a change of a fact moves the means of the machine: a fact that withdraws means
/// applies at once, one that gives some back waits `setting.fact_settle_ms`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Means {
    /// The fact does not change, or its change gives and takes nothing: applied at once.
    Neutral,
    /// More is more means (cores, memory, quota).
    MoreIsMore,
    /// More is fewer means (units occupied by threads of the engine).
    MoreIsFewer,
    /// `true` is fewer means (energy saving, throttled).
    TrueIsFewer,
    /// A choice whose later names give fewer means (`normal`, `warning`, `critical`).
    Ordered(&'static [&'static str]),
}

impl Means {
    /// Whether going from `old` to `new` gives means back.
    pub fn gives_back(self, old: &FactValue, new: &FactValue) -> bool {
        match self {
            Self::Neutral => false,
            Self::MoreIsMore => matches!(
                (old.as_number(), new.as_number()),
                (Some(old), Some(new)) if new > old
            ),
            Self::MoreIsFewer => matches!(
                (old.as_number(), new.as_number()),
                (Some(old), Some(new)) if new < old
            ),
            Self::TrueIsFewer => {
                matches!((old, new), (FactValue::Bool(true), FactValue::Bool(false)))
            }
            Self::Ordered(names) => {
                let rank = |value: &FactValue| match value {
                    FactValue::Text(text) => names.iter().position(|name| **name == **text),
                    _ => None,
                };
                matches!((rank(old), rank(new)), (Some(old), Some(new)) if new < old)
            }
        }
    }
}

/// What the engine knows of one fact: its name (`prefix.*` for a family), who gives it,
/// whether it changes while running and how its changes move the means of the machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KnownFact {
    /// The name, or `prefix.*` for a family of facts.
    pub name: &'static str,
    /// Who gives it.
    pub provider: &'static str,
    /// Whether it changes while running.
    pub changes: bool,
    /// How a change moves the means of the machine.
    pub means: Means,
    /// Whether it names a machine rather than describes it (`cpu.model`, `os.version`): a
    /// platform that matches only on such facts does not know a device made after the game.
    pub names_machine: bool,
}

/// The levels of memory pressure, from the least to the most pressing.
pub const PRESSURE_LEVELS: &[&str] = &["normal", "warning", "critical"];

/// The thermal states, from the coolest.
pub const THERMAL_STATES: &[&str] = &["cool", "warm", "hot", "overheat"];

/// The classes of devices of `device.class`.
pub const DEVICE_CLASSES: &[&str] = &[
    "desktop", "laptop", "console", "handheld", "tablet", "phone", "browser",
];

/// The names of the facts of [`KNOWN_FACTS`], one constant each: the one source of a name, which
/// the table and the readers of the facade take.
pub mod fact_names {
    /// `os`: the system.
    pub const OS: &str = "os";
    /// `os.version`: the version of the system.
    pub const OS_VERSION: &str = "os.version";
    /// `arch`: the architecture of the processor.
    pub const ARCH: &str = "arch";
    /// `os.user_config_dir`: the folder of configuration of the user.
    pub const USER_CONFIG_DIR: &str = "os.user_config_dir";
    /// `os.user_data_dir`: the folder of data of the user.
    pub const USER_DATA_DIR: &str = "os.user_data_dir";
    /// `os.user_cache_dir`: the folder of cache of the user.
    pub const USER_CACHE_DIR: &str = "os.user_cache_dir";
    /// `os.user_runtime_dir`: the folder of run of the user.
    pub const USER_RUNTIME_DIR: &str = "os.user_runtime_dir";
    /// `cpu.model`: the model of the processor.
    pub const CPU_MODEL: &str = "cpu.model";
    /// `cpu.levels`: the levels of cores.
    pub const CPU_LEVELS: &str = "cpu.levels";
    /// `cpu.allowed_units`: the units the process may run on.
    pub const CPU_ALLOWED_UNITS: &str = "cpu.allowed_units";
    /// `cpu.quota`: the share of the processors a container gives.
    pub const CPU_QUOTA: &str = "cpu.quota";
    /// `cpu.occupied_units`: the units other hosts of the machine occupy.
    pub const CPU_OCCUPIED_UNITS: &str = "cpu.occupied_units";
    /// `cpu.available_total`: the units the process may use.
    pub const CPU_AVAILABLE_TOTAL: &str = "cpu.available_total";
    /// `cpu.throttled`: whether the processor runs slowed.
    pub const CPU_THROTTLED: &str = "cpu.throttled";
    /// `cpu.level_ratio`: the ratio between levels of cores.
    pub const CPU_LEVEL_RATIO: &str = "cpu.level_ratio";
    /// `clock.resolution_ns`: the resolution of the monotonic clock.
    pub const CLOCK_RESOLUTION_NS: &str = "clock.resolution_ns";
    /// `cpu.cache_line_bytes`: the line of the cache.
    pub const CPU_CACHE_LINE_BYTES: &str = "cpu.cache_line_bytes";
    /// `memory.page_bytes`: the page of the memory.
    pub const MEMORY_PAGE_BYTES: &str = "memory.page_bytes";
    /// `memory.total_bytes`: the physical memory.
    pub const MEMORY_TOTAL_BYTES: &str = "memory.total_bytes";
    /// `memory.allowed_bytes`: the memory the process may use.
    pub const MEMORY_ALLOWED_BYTES: &str = "memory.allowed_bytes";
    /// `memory.pressure`: the pressure on the memory of the machine.
    pub const MEMORY_PRESSURE: &str = "memory.pressure";
    /// `memory.returns_to_system`: whether memory freed returns to the system.
    pub const MEMORY_RETURNS_TO_SYSTEM: &str = "memory.returns_to_system";
    /// `memory.copy_saturation_threads`: the threads past which a copy of memory saturates.
    pub const MEMORY_COPY_SATURATION_THREADS: &str = "memory.copy_saturation_threads";
    /// `power.low_power_mode`: the low power mode.
    pub const POWER_LOW_POWER_MODE: &str = "power.low_power_mode";
    /// `power.thermal_state`: the thermal state.
    pub const POWER_THERMAL_STATE: &str = "power.thermal_state";
    /// `host.kind`: the kind of the host.
    pub const HOST_KIND: &str = "host.kind";
    /// `host.profile`: the profile of launch of the host.
    pub const HOST_PROFILE: &str = "host.profile";
    /// `host.caller_may_wait`: whether the calling thread of the host may wait.
    pub const HOST_CALLER_MAY_WAIT: &str = "host.caller_may_wait";
    /// `device.class`: the class of the device.
    pub const DEVICE_CLASS: &str = "device.class";
    /// `platform.a11y.`: what the name of each fact of accessibility of the platform starts
    /// with; the registry reads it to know a rule that reads one of them.
    pub(crate) const PLATFORM_A11Y_PREFIX: &str = "platform.a11y.";
    /// `platform.a11y.*`: the family of the facts of accessibility of the platform.
    pub(crate) const PLATFORM_A11Y: &str = t3dd_base::joined_text!(PLATFORM_A11Y_PREFIX, "*");
    /// `gpu.adapter_count`: the adapters the module `gpu` may open.
    pub const GPU_ADAPTER_COUNT: &str = "gpu.adapter_count";
    /// `gpu.unified_memory`: whether the memory of the adapter open is the processor's.
    pub const GPU_UNIFIED_MEMORY: &str = "gpu.unified_memory";
    /// `gpu.memory.device_bytes`: the memory of the adapter open.
    pub const GPU_MEMORY_DEVICE_BYTES: &str = "gpu.memory.device_bytes";
    /// `gpu.memory.budget_bytes`: the resident budget the system gives the device.
    pub const GPU_MEMORY_BUDGET_BYTES: &str = "gpu.memory.budget_bytes";
    /// `gpu.tile_based`: whether the adapter open renders by tiles.
    pub const GPU_TILE_BASED: &str = "gpu.tile_based";
    /// `gpu.render_pass_tier`: the tier of the render passes, under Direct3D 12 only.
    pub const GPU_RENDER_PASS_TIER: &str = "gpu.render_pass_tier";
    /// `gpu.api`: the generation of API the device speaks.
    pub const GPU_API: &str = "gpu.api";
    /// `gpu.family`: the family of the adapter open.
    pub const GPU_FAMILY: &str = "gpu.family";
    /// `gpu.queue.async_native`: whether the asynchronous compute takes its native path.
    pub const GPU_QUEUE_ASYNC_NATIVE: &str = "gpu.queue.async_native";
    /// `gpu.indirect_level`: the highest level of driving by the GPU in use.
    pub const GPU_INDIRECT_LEVEL: &str = "gpu.indirect_level";
    /// `gpu.mesh`: whether the mesh shaders take their native path.
    pub const GPU_MESH: &str = "gpu.mesh";
    /// `gpu.rays`: whether the rays take their native path.
    pub const GPU_RAYS: &str = "gpu.rays";
    /// `display.count`: the displays the module `window` read.
    pub const DISPLAY_COUNT: &str = "display.count";
    /// `display.max_refresh_hz`: the highest cadence read, nominal or top of a variable range.
    pub const DISPLAY_MAX_REFRESH_HZ: &str = "display.max_refresh_hz";
    /// `display.any_hdr`: whether a display shows more than the standard range.
    pub const DISPLAY_ANY_HDR: &str = "display.any_hdr";
    /// `display.any_variable_refresh`: whether a display refreshes at a variable cadence.
    pub const DISPLAY_ANY_VARIABLE_REFRESH: &str = "display.any_variable_refresh";
    /// `render.working_color_space`: the space of the colour of the views, by its name.
    pub const RENDER_WORKING_COLOR_SPACE: &str = "render.working_color_space";
    /// `platform.appearance.scrollbars`: when the system shows its bars of scrolling, `always` or
    /// `while_scrolling`, as the person chose; absent where it is not read.
    pub const PLATFORM_APPEARANCE_SCROLLBARS: &str = "platform.appearance.scrollbars";
}

/// The modules that give facts, as the table of the known facts names them
/// (`KnownFact::provider`): the settings are under these modules and do not see the constant that
/// declares each name, so the name is held here once, and the module checks it against its own
/// declaration (`t3dd_base::named_below!`, `001-socle-du-moteur-et-reglages/241-reglages-decision-061-zero-doublon-tout-verifier-sans-exception.md`).
pub mod fact_providers {
    /// The module `window`, which gives the facts of the displays; checked by `t3dd_platform`.
    pub const WINDOW: &str = "window";
    /// The module `gpu`, which gives the facts of the adapter; checked by `t3dd_gpu`.
    pub const GPU: &str = "gpu";
    /// The module `render`, which gives the space of the colour of its views; checked by
    /// `t3dd_renderer`.
    pub const RENDER: &str = "render";
    /// The module `system_ui`, which gives how the system shows its bars of scrolling; checked by
    /// `t3dd_system_ui`.
    pub const SYSTEM_UI: &str = "system_ui";
}

// The name `t3dd_alloc`, below the settings, gives a fact it names in a refusal, beside the name
// of its declaration.
t3dd_base::named_below! {
    fact_names::MEMORY_RETURNS_TO_SYSTEM => t3dd_alloc::settings::names::MEMORY_RETURNS_TO_SYSTEM,
}

/// The facts of P1 (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.6, §3.18, §3.4): the table a design
/// completes when it adds a fact (the GPU and the display in P2).
pub const KNOWN_FACTS: &[KnownFact] = &[
    known(fact_names::OS, "facade", false, Means::Neutral),
    naming(fact_names::OS_VERSION, "facade"),
    known(fact_names::ARCH, "facade", false, Means::Neutral),
    known(fact_names::USER_CONFIG_DIR, "facade", false, Means::Neutral),
    known(fact_names::USER_DATA_DIR, "facade", false, Means::Neutral),
    known(fact_names::USER_CACHE_DIR, "facade", false, Means::Neutral),
    known(
        fact_names::USER_RUNTIME_DIR,
        "facade",
        false,
        Means::Neutral,
    ),
    naming(fact_names::CPU_MODEL, "t3dd_topology"),
    known(
        fact_names::CPU_LEVELS,
        "t3dd_topology",
        true,
        Means::MoreIsMore,
    ),
    known(
        fact_names::CPU_ALLOWED_UNITS,
        "t3dd_topology",
        true,
        Means::MoreIsMore,
    ),
    known(
        fact_names::CPU_QUOTA,
        "t3dd_topology",
        true,
        Means::MoreIsMore,
    ),
    known(
        fact_names::CPU_OCCUPIED_UNITS,
        "t3dd_tasks",
        true,
        Means::MoreIsFewer,
    ),
    known(
        fact_names::CPU_AVAILABLE_TOTAL,
        "t3dd_tasks",
        true,
        Means::MoreIsMore,
    ),
    known(
        fact_names::CPU_THROTTLED,
        "facade",
        true,
        Means::TrueIsFewer,
    ),
    known(fact_names::CPU_LEVEL_RATIO, "facade", true, Means::Neutral),
    known(
        fact_names::CLOCK_RESOLUTION_NS,
        "facade",
        false,
        Means::Neutral,
    ),
    known(
        fact_names::CPU_CACHE_LINE_BYTES,
        "t3dd_alloc",
        false,
        Means::Neutral,
    ),
    known(
        fact_names::MEMORY_PAGE_BYTES,
        "t3dd_alloc",
        false,
        Means::Neutral,
    ),
    known(
        fact_names::MEMORY_TOTAL_BYTES,
        "t3dd_alloc",
        false,
        Means::Neutral,
    ),
    known(
        fact_names::MEMORY_ALLOWED_BYTES,
        "t3dd_alloc",
        true,
        Means::MoreIsMore,
    ),
    known(
        fact_names::MEMORY_PRESSURE,
        "t3dd_alloc",
        true,
        Means::Ordered(PRESSURE_LEVELS),
    ),
    known(
        fact_names::MEMORY_RETURNS_TO_SYSTEM,
        "t3dd_alloc",
        false,
        Means::Neutral,
    ),
    known(
        fact_names::MEMORY_COPY_SATURATION_THREADS,
        "facade",
        true,
        Means::Neutral,
    ),
    known(
        fact_names::POWER_LOW_POWER_MODE,
        "t3dd_topology",
        true,
        Means::TrueIsFewer,
    ),
    known(
        fact_names::POWER_THERMAL_STATE,
        "t3dd_topology",
        true,
        Means::Ordered(THERMAL_STATES),
    ),
    known(fact_names::HOST_KIND, "facade", false, Means::Neutral),
    known(fact_names::HOST_PROFILE, "facade", false, Means::Neutral),
    known(
        fact_names::HOST_CALLER_MAY_WAIT,
        "facade",
        false,
        Means::Neutral,
    ),
    known(fact_names::DEVICE_CLASS, "facade", false, Means::Neutral),
    known(fact_names::PLATFORM_A11Y, "facade", true, Means::Neutral),
    // The facts of the displays the module `window` gives (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md §3.8).
    known(
        fact_names::DISPLAY_COUNT,
        fact_providers::WINDOW,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::DISPLAY_MAX_REFRESH_HZ,
        fact_providers::WINDOW,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::DISPLAY_ANY_HDR,
        fact_providers::WINDOW,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::DISPLAY_ANY_VARIABLE_REFRESH,
        fact_providers::WINDOW,
        true,
        Means::Neutral,
    ),
    // No module `audio` is declared yet: the family and the name of the module that will give it
    // are written here only, the one place, until that module declares them.
    known("audio.device.*", "audio", true, Means::Neutral),
    known(
        fact_names::GPU_ADAPTER_COUNT,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_UNIFIED_MEMORY,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_MEMORY_DEVICE_BYTES,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_MEMORY_BUDGET_BYTES,
        fact_providers::GPU,
        true,
        Means::MoreIsMore,
    ),
    known(
        fact_names::GPU_TILE_BASED,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_RENDER_PASS_TIER,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_API,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_FAMILY,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_QUEUE_ASYNC_NATIVE,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_INDIRECT_LEVEL,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_MESH,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::GPU_RAYS,
        fact_providers::GPU,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::RENDER_WORKING_COLOR_SPACE,
        fact_providers::RENDER,
        true,
        Means::Neutral,
    ),
    known(
        fact_names::PLATFORM_APPEARANCE_SCROLLBARS,
        fact_providers::SYSTEM_UI,
        true,
        Means::Neutral,
    ),
];

const fn known(
    name: &'static str,
    provider: &'static str,
    changes: bool,
    means: Means,
) -> KnownFact {
    KnownFact {
        name,
        provider,
        changes,
        means,
        names_machine: false,
    }
}

/// A fact that names the machine: it does not change and moves no means.
const fn naming(name: &'static str, provider: &'static str) -> KnownFact {
    KnownFact {
        names_machine: true,
        ..known(name, provider, false, Means::Neutral)
    }
}

/// What the engine knows of the fact `name`: the line of that exact name first, else the
/// family whose prefix is the longest. The one rule of the names of the facts and of their
/// families, which the modules read too. One walk of a static table, off the frame.
pub fn known_fact(name: &str) -> Option<&'static KnownFact> {
    known_in(KNOWN_FACTS, name)
}

/// The line of `table` that knows `name`: its exact name first, else the family of the longest
/// prefix — of two as long, the later. One walk: the line of the exact name ends it, and the
/// longest family met so far is kept until then.
fn known_in(table: &'static [KnownFact], name: &str) -> Option<&'static KnownFact> {
    let mut family: Option<&'static KnownFact> = None;
    for fact in table {
        if fact.name == name {
            return Some(fact);
        }
        if fact.name.ends_with(".*")
            && name_matches(fact.name, name)
            && family.is_none_or(|kept| fact.name.len() >= kept.name.len())
        {
            family = Some(fact);
        }
    }
    family
}

/// Whether `name` is `pattern`, or falls under the family `pattern` (`gpu.*`).
pub fn name_matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix(".*") {
        Some(prefix) => name
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('.')),
        None => pattern == name,
    }
}

/// What a derived default sees: the facts and the settings it declares, nothing else. A
/// fact or a setting it does not declare reads as absent, in every build: a rule cannot
/// depend on more than it says.
pub struct FactView<'f> {
    facts: &'f FactSet,
    reads: &'static [&'static str],
    settings: Option<&'f dyn SettingLookup>,
}

/// Where a view reads the settings: the registry, in the context of the value it derives.
pub(crate) trait SettingLookup {
    /// The value of the setting `name` in the context of the view.
    fn setting(&self, name: &str) -> Option<&SettingValue>;
}

impl<'f> FactView<'f> {
    /// A view of `facts` limited to `reads`, without settings: what a rule that reads only
    /// facts sees, and what a test of a rule gives it.
    pub fn of_facts(facts: &'f FactSet, reads: &'static [&'static str]) -> Self {
        Self {
            facts,
            reads,
            settings: None,
        }
    }

    pub(crate) fn with_settings(
        facts: &'f FactSet,
        reads: &'static [&'static str],
        settings: &'f dyn SettingLookup,
    ) -> Self {
        Self {
            facts,
            reads,
            settings: Some(settings),
        }
    }

    fn declared(&self, name: &str) -> bool {
        self.reads.iter().any(|read| name_matches(read, name))
    }

    /// The fact `name`; absent when the rule does not declare it.
    pub fn fact(&self, name: &str) -> &'f FactValue {
        if self.declared(name) {
            self.facts.get(name)
        } else {
            &ABSENT
        }
    }

    /// The fact `name` as a count.
    pub fn unsigned(&self, name: &str) -> Option<u64> {
        match self.fact(name) {
            FactValue::Unsigned(value) => Some(*value),
            _ => None,
        }
    }

    /// The fact `name` as a real number.
    pub fn float(&self, name: &str) -> Option<f64> {
        match self.fact(name) {
            FactValue::Float(value) => Some(*value),
            _ => None,
        }
    }

    /// The fact `name` as a boolean.
    pub fn boolean(&self, name: &str) -> Option<bool> {
        match self.fact(name) {
            FactValue::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// The fact `name` as a text.
    pub fn text(&self, name: &str) -> Option<&'f str> {
        match self.fact(name) {
            FactValue::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The folder `folder` under the folder the text fact `name` gives, as a text setting;
    /// empty where the system gives no such folder, or where the path is not text.
    pub fn folder_under(&self, name: &str, folder: &str) -> SettingValue {
        let path = self
            .text(name)
            .map(|base| std::path::PathBuf::from(base).join(folder))
            .and_then(|path| path.to_str().map(str::to_owned))
            .unwrap_or_default();
        SettingValue::Text(path.into_boxed_str())
    }

    /// The fact `name` as levels of cores; none when absent.
    pub fn levels(&self, name: &str) -> &'f [CpuLevel] {
        match self.fact(name) {
            FactValue::Levels(levels) => levels,
            _ => &[],
        }
    }

    /// The value of the setting `name`, in the context of the value derived; `None` when the
    /// rule does not declare it.
    pub fn setting(&self, name: &str) -> Option<&SettingValue> {
        if !self.declared(name) {
            return None;
        }
        self.settings.and_then(|settings| settings.setting(name))
    }

    /// The setting `name` as a whole number; `None` when the rule does not declare it, or when
    /// it is not one (`001-socle-du-moteur-et-reglages/249-reglages-decision-069-un-reglage-lu-par-une-regle-comme-nombre-enti.md`).
    pub fn setting_unsigned(&self, name: &str) -> Option<u64> {
        self.setting(name).and_then(SettingValue::as_unsigned)
    }

    /// The setting `name` as a whole number of 32 bits; `None` when the rule does not declare it,
    /// or when it is not one, or past `u32::MAX`.
    pub fn setting_u32(&self, name: &str) -> Option<u32> {
        self.setting_unsigned(name)
            .and_then(|value| u32::try_from(value).ok())
    }

    /// The setting `name` as a whole number of 32 bits, or `default` where [`Self::setting_u32`]
    /// gives none.
    pub fn setting_u32_or(&self, name: &str, default: u32) -> u32 {
        self.setting_u32(name).unwrap_or(default)
    }

    /// The setting `name` as a real; `None` when the rule does not declare it, or when it is not
    /// one.
    pub fn setting_float(&self, name: &str) -> Option<f64> {
        self.setting(name).and_then(SettingValue::as_float)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(name: &str, available: u32, max: u32) -> CpuLevel {
        let name = t3dd_base::test_support::name_key(name);
        CpuLevel {
            name,
            available,
            max,
            l1d_bytes: 65_536,
            l2_bytes: 4_194_304,
            cores_per_l2: 4,
            threads_per_core: 0,
            available_cores: 0,
            frame_workers: 0,
        }
    }

    #[test]
    fn units_in_use_is_the_least_of_available_and_max() {
        assert_eq!(level("quota", 3, 8).units_in_use(), 3);
        assert_eq!(level("whole", 8, 8).units_in_use(), 8);
        assert_eq!(level("over", 12, 8).units_in_use(), 8);
        assert_eq!(level("barred", 0, 8).units_in_use(), 0);
    }

    #[test]
    fn a_view_reads_only_what_it_declares() {
        let facts = FactSet::new()
            .with(
                fact_names::MEMORY_ALLOWED_BYTES,
                FactValue::Unsigned(1 << 30),
            )
            .with("gpu.memory_bytes", FactValue::Unsigned(1 << 28))
            .with(fact_names::OS, FactValue::Text("macos".into()));
        let view = FactView::of_facts(&facts, &[fact_names::MEMORY_ALLOWED_BYTES, "gpu.*"]);
        assert_eq!(
            view.unsigned(fact_names::MEMORY_ALLOWED_BYTES),
            Some(1 << 30)
        );
        assert_eq!(view.unsigned("gpu.memory_bytes"), Some(1 << 28));
        assert_eq!(view.text(fact_names::OS), None);
        assert!(!view.fact(fact_names::OS).is_present());
        assert_eq!(view.setting("task.frame_workers"), None);
    }

    #[test]
    fn sets_keep_names_in_order_and_replace() {
        let mut facts = FactSet::new()
            .with("b", FactValue::Bool(true))
            .with("a", FactValue::Unsigned(1));
        facts.set("a", FactValue::Unsigned(2));
        let names: Vec<_> = facts.iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(facts.get("a"), &FactValue::Unsigned(2));
        assert_eq!(facts.get("c"), &FactValue::Absent);
        assert_eq!(facts.len(), 2);
    }

    #[test]
    fn families_match_their_members_only() {
        assert!(name_matches("gpu.*", "gpu.memory_bytes"));
        assert!(!name_matches("platform.a11y.*", "platform.a11y"));
        assert!(!name_matches("gpu.*", "gpu"));
        assert!(!name_matches("gpu.*", "gpux.memory"));
        assert!(known_fact("platform.a11y.text_scale").is_some());
        assert!(known_fact(fact_names::CPU_LEVELS).is_some());
        assert!(known_fact("cpu.made_up").is_none());
    }

    #[test]
    fn means_given_back_wait_and_withdrawn_do_not() {
        let fewer = FactValue::Levels(Box::new([level("p", 2, 8)]));
        let more = FactValue::Levels(Box::new([level("p", 8, 8)]));
        assert!(Means::MoreIsMore.gives_back(&fewer, &more));
        assert!(!Means::MoreIsMore.gives_back(&more, &fewer));
        let pressure = Means::Ordered(PRESSURE_LEVELS);
        let critical = FactValue::Text("critical".into());
        let normal = FactValue::Text("normal".into());
        assert!(pressure.gives_back(&critical, &normal));
        assert!(!pressure.gives_back(&normal, &critical));
        assert!(Means::TrueIsFewer.gives_back(&FactValue::Bool(true), &FactValue::Bool(false)));
        assert!(!Means::Neutral.gives_back(&FactValue::Bool(true), &FactValue::Bool(false)));
        assert_eq!(available_units(&[level("p", 2, 8), level("e", 4, 4)]), 6);
    }

    /// The facts of the tests: a family of one provider, and an exact name under it of another;
    /// a family nested in another, written before it, and one written after it.
    static TABLE: &[KnownFact] = &[
        known("test.reader.*", "facade", true, Means::Neutral),
        known("test.reader.screen", "window", true, Means::Neutral),
        known("test.*", "base", true, Means::Neutral),
        known("test.reader.braille.*", "braille", true, Means::Neutral),
    ];

    /// The line of an exact name wins over the family it falls under, written before it; a name
    /// of the family is the family's, and a family nested in another wins over it by its longer
    /// prefix, whether it is written before or after it.
    #[test]
    fn an_exact_fact_wins_over_its_family() {
        let provider = |name: &str| known_in(TABLE, name).map(|fact| fact.provider);
        assert_eq!(provider("test.reader.screen"), Some("window"));
        assert_eq!(provider("test.reader.braille"), Some("facade"));
        assert_eq!(provider("test.reader.braille.dots"), Some("braille"));
        assert_eq!(provider("test.other"), Some("base"));
        assert_eq!(provider("elsewhere"), None);
    }

    /// The members of a family are its range in the set, in order, and nothing around it: a
    /// name that only shares the beginning, the name of the family itself, the facts after. A
    /// pattern that ends in `*` without the dot before it is a name, as for `name_matches`.
    #[test]
    fn family_members_are_its_range() {
        let facts = FactSet::new()
            .with("gpu", FactValue::Unsigned(1))
            .with("gpu.memory", FactValue::Unsigned(2))
            .with("gpu.name", FactValue::Unsigned(3))
            .with("gpux.memory", FactValue::Unsigned(4))
            .with(fact_names::OS, FactValue::Unsigned(5));
        let names: Vec<&str> = facts.members("gpu.*").map(|(name, _)| name).collect();
        assert_eq!(names, ["gpu.memory", "gpu.name"]);
        // A pattern made at run time reads the same family.
        let made = String::from("gpu.*");
        assert_eq!(facts.members(&made).count(), names.len());
        let exact: Vec<&str> = facts
            .members(fact_names::OS)
            .map(|(name, _)| name)
            .collect();
        assert_eq!(exact, [fact_names::OS]);
        assert_eq!(facts.members("audio.*").count(), 0);
        let unnamed = FactSet::new()
            .with("gpu.memory", FactValue::Unsigned(2))
            .with("gpux.memory", FactValue::Unsigned(4));
        assert_eq!(unnamed.members("gpu*").count(), 0);
        assert!(!name_matches("gpu*", "gpu.memory"));
    }

    /// Each fact of the module `gpu` has its own line, the module its provider: the budget,
    /// the one whose growth waits, moves the means; none names a machine.
    #[test]
    fn every_gpu_fact_has_its_own_line() {
        let gpu: Vec<&KnownFact> = KNOWN_FACTS
            .iter()
            .filter(|fact| name_matches("gpu.*", fact.name))
            .collect();
        assert_eq!(gpu.len(), 12);
        for fact in gpu {
            assert_eq!(
                known_fact(fact.name).map(|known| known.name),
                Some(fact.name)
            );
            assert_eq!(fact.provider, fact_providers::GPU, "{}", fact.name);
            assert!(fact.changes && !fact.names_machine, "{}", fact.name);
            let means = if fact.name == fact_names::GPU_MEMORY_BUDGET_BYTES {
                Means::MoreIsMore
            } else {
                Means::Neutral
            };
            assert_eq!(fact.means, means, "{}", fact.name);
        }
    }
}
