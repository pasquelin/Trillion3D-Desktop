//! A topology given as data: what a reading of the system gives, what a test or the given
//! facts of the settings describe (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/006-ordonnanceur-suivre-le-materiel-en-marche-de.md §3.21). One form for both, so
//! that a machine read and a machine described go through the same building and the same
//! checks.

use core::fmt;

use t3dd_base::{NAME_KEY_MAX_BYTES, NameKey};

use crate::units::UnitSet;

/// The name of a level of cores: a short name of the engine (`t3dd_base::NameKey`, lower
/// `snake_case` ASCII, at most `NAME_KEY_MAX_BYTES`). Held inline: a label never allocates.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LevelLabel {
    key: NameKey,
}

/// The label of a level whose system name has nothing to keep.
const UNNAMED: &str = "unnamed";
/// Its key, checked when compiling: the fallback of a text outside the grammar, which the
/// writing of a label never gives.
const UNNAMED_KEY: NameKey = match NameKey::new(UNNAMED) {
    Ok(key) => key,
    Err(_) => panic!("`unnamed` is a short name"),
};
/// The prefix of a label that would start with something other than a letter.
const LABEL_PREFIX: &str = "level_";
/// The prefix of the label of a level the system does not name, before its rank.
const RANK_PREFIX: &str = "level";

/// The text of a label being written, on the stack: never more than a short name holds.
struct LabelText {
    len: usize,
    bytes: [u8; NAME_KEY_MAX_BYTES],
}

impl LabelText {
    const fn new() -> Self {
        Self {
            len: 0,
            bytes: [0; NAME_KEY_MAX_BYTES],
        }
    }

    /// Appends the ASCII `bytes`, up to the bound.
    fn push(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if self.len >= NAME_KEY_MAX_BYTES {
                return;
            }
            self.bytes[self.len] = byte;
            self.len += 1;
        }
    }

    /// The label of the text written.
    fn label(&self) -> LevelLabel {
        let key = core::str::from_utf8(&self.bytes[..self.len])
            .ok()
            .and_then(|text| NameKey::new(text).ok())
            .unwrap_or(UNNAMED_KEY);
        LevelLabel { key }
    }
}

impl fmt::Write for LabelText {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text.as_bytes());
        Ok(())
    }
}

impl LevelLabel {
    /// The label of a name the system gives (`Performance`, `cpu_atom`): lower case, every
    /// other character an underscore, `level_` before a name that does not start with a
    /// letter, cut at `NAME_KEY_MAX_BYTES` (a label names, it is never read back as data).
    pub fn from_system_name(name: &str) -> Self {
        let mut text = LabelText::new();
        let trimmed = name.trim();
        if !trimmed.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let prefix = if trimmed.is_empty() {
                UNNAMED
            } else {
                LABEL_PREFIX
            };
            text.push(prefix.as_bytes());
        }
        for character in trimmed.chars() {
            let byte = if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '_'
            };
            text.push(byte.encode_utf8(&mut [0; char::MAX_LEN_UTF8]).as_bytes());
        }
        text.label()
    }

    /// The label `level<rank>`, for a level the system does not name; written without
    /// allocating.
    pub fn ranked(rank: u8) -> Self {
        use fmt::Write as _;
        let mut text = LabelText::new();
        // Writing to the text on the stack cannot fail: it keeps what fits.
        let _ = write!(text, "{RANK_PREFIX}{rank}");
        text.label()
    }

    /// The short name of the label.
    pub fn key(&self) -> NameKey {
        self.key
    }

    /// The text of the label.
    pub fn as_str(&self) -> &str {
        self.key.as_str()
    }
}

impl fmt::Display for LevelLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for LevelLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LevelLabel({})", self.as_str())
    }
}

/// How the levels of cores were told apart: the link of the chain that served (§3.23,
/// point 2). Linux walks the chain in this order; the other systems give one of them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CapacitySource {
    /// The capacity of each core, given by the system (`cpu_capacity` under Linux).
    Capacity,
    /// The highest frequency of each core, taken for its capacity.
    MaxFrequency,
    /// The type of each core (Linux: the core and atom lists of a hybrid processor;
    /// Windows: the efficiency class), without a capacity.
    CoreType,
    /// The order and the names of the levels only (macOS, iOS), or nothing that tells the
    /// cores apart.
    NamesOnly,
}

impl CapacitySource {
    /// The name `task.topology.get` gives.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Capacity => "capacity",
            Self::MaxFrequency => "max_frequency",
            Self::CoreType => "core_type",
            Self::NamesOnly => "names_only",
        }
    }
}

/// A fact of the topology or of the energy state that may be absent, with its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TopologyFact {
    /// The levels of cores themselves.
    Levels,
    /// The capacity of the levels.
    LevelCapacity,
    /// Which cores are threads of one core: without it, each logical processor counts as
    /// a core.
    HardwareThreads,
    /// The mask of the units the process may use.
    AllowedMask,
    /// The share of processor time given to the process.
    Quota,
    /// The units allocated to another process (Windows processor sets).
    UnitsAllocatedElsewhere,
    /// The groups of units that share a last level of cache.
    CacheDomains,
    /// The memory nodes.
    MemoryNodes,
    /// The low power mode of the system.
    LowPowerMode,
    /// The thermal state of the machine.
    ThermalState,
}

impl TopologyFact {
    /// The name of the fact, as the settings and `task.topology.get` name it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Levels => "cpu.levels",
            Self::LevelCapacity => "cpu.levels.capacity",
            Self::HardwareThreads => "cpu.levels.threads_per_core",
            Self::AllowedMask => "cpu.allowed_units",
            Self::Quota => "cpu.quota",
            Self::UnitsAllocatedElsewhere => "cpu.units_allocated_elsewhere",
            Self::CacheDomains => "cpu.domains",
            Self::MemoryNodes => "cpu.memory_nodes",
            Self::LowPowerMode => "power.low_power_mode",
            Self::ThermalState => "power.thermal_state",
        }
    }
}

/// A fact that is not known, and why: kept with the topology, never dropped in silence
/// (DEC-142).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AbsentFact {
    /// The fact.
    pub fact: TopologyFact,
    /// Why it is absent, and what is taken instead.
    pub reason: &'static str,
}

/// Why `fact` is absent among `absent`, when it is.
pub(crate) fn absent_reason_in(absent: &[AbsentFact], fact: TopologyFact) -> Option<&'static str> {
    absent
        .iter()
        .find(|absent| absent.fact == fact)
        .map(|absent| absent.reason)
}

/// The share of processor time a process is given, as the system writes it: `runtime` in
/// every `period` (Linux control groups). 2.5 processors: 250 000 in 100 000.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CpuQuota {
    /// The time the process may run in each period, in microseconds.
    pub runtime_us: u64,
    /// The period, in microseconds.
    pub period_us: u64,
}

impl CpuQuota {
    /// The share in processors (2.5 for 250 000 in 100 000).
    pub fn processors(self) -> f64 {
        t3dd_base::noise::real(self.runtime_us) / t3dd_base::noise::real(self.period_us)
    }

    /// The share rounded up to whole processors, at least one (§3.3, rule 1: the fraction
    /// above the whole part goes to the service family, which sleeps most of the time).
    pub fn whole_processors(self) -> u32 {
        let whole = self.runtime_us.div_ceil(self.period_us.max(1)).max(1);
        t3dd_base::saturated_u32_of(whole)
    }
}

/// One level of cores, as the system gives it or as a test describes it, from the fastest
/// level to the slowest.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LevelDescription {
    /// Its name.
    pub label: LevelLabel,
    /// Its capacity, in any positive unit shared by the levels (the system's capacity, a
    /// frequency, or the share of the fastest level); `None` when the system does not give
    /// it.
    pub capacity: Option<f32>,
    /// The cores the system makes available now.
    pub cores: u16,
    /// The most cores the level may ever have in the life of the process.
    pub cores_max: u16,
    /// The hardware threads of each core.
    pub threads_per_core: u8,
    /// The cores that share one cache of the second level (0: not given).
    pub cores_per_l2: u16,
    /// The first level data cache of a core, in bytes (0: not given).
    pub l1d_bytes: u32,
    /// The second level cache, in bytes (0: not given).
    pub l2_bytes: u64,
}

impl LevelDescription {
    /// A level of `cores` cores of one thread each, all of them available, without
    /// capacity nor caches.
    pub fn cores(label: &str, cores: u16) -> Self {
        Self {
            label: LevelLabel::from_system_name(label),
            capacity: None,
            cores,
            cores_max: cores,
            threads_per_core: 1,
            cores_per_l2: 0,
            l1d_bytes: 0,
            l2_bytes: 0,
        }
    }

    /// The same level, with a capacity.
    pub fn with_capacity(mut self, capacity: f32) -> Self {
        self.capacity = Some(capacity);
        self
    }

    /// The same level, with `threads` hardware threads per core.
    pub fn with_threads(mut self, threads: u8) -> Self {
        self.threads_per_core = threads;
        self
    }
}

/// One logical processor, when the system names them: its identifier, its level, the
/// physical core it belongs to (a number shared by the threads of one core) and its memory
/// node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct UnitDescription {
    /// The identifier the system gives it.
    pub os_id: u16,
    /// The rank of its level in `TopologyDescription::levels`.
    pub level: u8,
    /// Its physical core: equal for the threads of one core, distinct otherwise.
    pub core: u32,
    /// The memory node it sits on (0 when the system gives none): a unit outside every cache
    /// domain is put in a domain of its own node.
    pub memory_node: u16,
}

/// A group of units that share a last level of cache, on one memory node.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DomainDescription {
    /// Its units.
    pub units: UnitSet,
    /// The size of the cache they share, when given.
    pub last_level_bytes: Option<u64>,
    /// The memory node it sits on.
    pub memory_node: u16,
}

/// A topology as data. `CpuTopology::from_description` builds and checks it; the reading of
/// each system produces one too.
#[derive(Clone, PartialEq, Debug)]
pub struct TopologyDescription {
    /// The levels, from the fastest to the slowest.
    pub levels: Vec<LevelDescription>,
    /// The logical processors; empty: they are numbered from 0 in the order of the
    /// levels, core by core, thread by thread.
    pub units: Vec<UnitDescription>,
    /// The units the process may use (an affinity mask); `None`: all of them.
    pub allowed: Option<UnitSet>,
    /// A count of units the process may use, given by the system without saying which;
    /// `None`: no such bound.
    pub units_bound: Option<u32>,
    /// The share of processor time given to the process; `None`: no quota.
    pub quota: Option<CpuQuota>,
    /// The units allocated to another process, taken out of the permitted ones; `None`:
    /// none known.
    pub units_allocated_elsewhere: Option<UnitSet>,
    /// The groups of units that share a last level of cache; empty: one group of all.
    pub domains: Vec<DomainDescription>,
    /// The most units the process may ever see, when the system gives more than the
    /// levels count (cores that may come online).
    pub units_max: Option<u32>,
    /// Whether the system tells the hardware threads of a core apart from cores.
    pub hardware_threads_told: bool,
    /// How the levels were told apart.
    pub capacity_source: CapacitySource,
    /// The cache line, in bytes, read once by the memory of the engine.
    pub line_bytes: u32,
    /// The page, in bytes, read once by the memory of the engine.
    pub page_bytes: u32,
    /// The facts that are not known, each with its reason.
    pub absent: Vec<AbsentFact>,
}

impl TopologyDescription {
    /// A machine of these levels, every unit permitted, one cache domain, the given line
    /// and page; cores and threads told apart; levels told apart by their names unless a
    /// level has a capacity.
    pub fn of_levels(levels: Vec<LevelDescription>, line_bytes: u32, page_bytes: u32) -> Self {
        let capacity_source = if levels.iter().all(|level| level.capacity.is_some()) {
            CapacitySource::Capacity
        } else {
            CapacitySource::NamesOnly
        };
        Self {
            levels,
            units: Vec::new(),
            allowed: None,
            units_bound: None,
            quota: None,
            units_allocated_elsewhere: None,
            domains: Vec::new(),
            units_max: None,
            hardware_threads_told: true,
            capacity_source,
            line_bytes,
            page_bytes,
            absent: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_the_grammar_of_a_short_name() {
        assert_eq!(
            LevelLabel::from_system_name("Performance").as_str(),
            "performance"
        );
        assert_eq!(
            LevelLabel::from_system_name(" Big-Core 2 ").as_str(),
            "big_core_2"
        );
        assert_eq!(LevelLabel::from_system_name("0x1").as_str(), "level_0x1");
        assert_eq!(LevelLabel::from_system_name("").as_str(), "unnamed");
        assert_eq!(LevelLabel::from_system_name("é").as_str(), "level__");
        assert_eq!(LevelLabel::ranked(2).as_str(), "level2");
        assert_eq!(LevelLabel::ranked(0).as_str(), "level0");
        assert_eq!(LevelLabel::ranked(40).as_str(), "level40");
        assert_eq!(LevelLabel::ranked(255).as_str(), "level255");
        assert_eq!(LevelLabel::ranked(7).key().as_str().len(), 6);
        assert_eq!(UNNAMED_KEY.as_str(), UNNAMED);
        let long = "a".repeat(NAME_KEY_MAX_BYTES * 2);
        assert_eq!(
            LevelLabel::from_system_name(&long).as_str().len(),
            NAME_KEY_MAX_BYTES
        );
        assert_eq!(format!("{:?}", LevelLabel::ranked(0)), "LevelLabel(level0)");
    }

    #[test]
    fn a_quota_rounds_up_to_whole_processors() {
        let quota = CpuQuota {
            runtime_us: 250_000,
            period_us: 100_000,
        };
        assert_eq!(quota.whole_processors(), 3);
        assert!((quota.processors() - 2.5).abs() < f64::EPSILON);
        let tiny = CpuQuota {
            runtime_us: 1,
            period_us: 100_000,
        };
        assert_eq!(tiny.whole_processors(), 1);
    }
}
