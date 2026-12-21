//! The topology of the processor: what the process may use, by level of cores, read off the
//! frame or given (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md §3.3, §3.21, §3.23 point 1).

use crate::description::{
    AbsentFact, CapacitySource, CpuQuota, DomainDescription, LevelLabel, TopologyDescription,
    TopologyFact, UnitDescription, absent_reason_in,
};
use crate::error::TopologyError;
use crate::units::UnitSet;

/// Where a topology comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TopologySource {
    /// Read on the machine (`read_topology`).
    Read,
    /// Given: a test, or the given facts of the settings (`setting.facts_override`,
    /// `--fact`, `setting.fact.simulate`).
    Given,
}

impl TopologySource {
    /// The name `task.topology.get` gives.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Given => "given",
        }
    }
}

/// One level of cores of a built topology, from the fastest (rank 0) to the slowest.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CoreLevel {
    /// Its rank: 0 is the fastest.
    pub rank: u8,
    /// Its name.
    pub label: LevelLabel,
    /// Its capacity relative to the fastest level the process may use (1 for that level),
    /// when the system gives both.
    pub capacity: Option<f32>,
    /// The cores the process may use: those with at least one permitted unit.
    pub cores_permitted: u16,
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
    /// The logical processors the process may use (`cpu.levels[].available`).
    pub units_permitted: u16,
}

impl CoreLevel {
    /// Whether the process may use one of its cores: a level in use.
    pub(crate) fn in_use(&self) -> bool {
        self.cores_permitted > 0
    }
}

/// A group of units that share a last level of cache, on one memory node.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CacheDomain {
    /// Its units, permitted or not.
    pub units: UnitSet,
    /// The size of the cache they share, when given.
    pub last_level_bytes: Option<u64>,
    /// The memory node it sits on.
    pub memory_node: u16,
}

/// What the process may use of the processor, by level of cores, with its caches, its
/// memory nodes, and the facts that could not be known. A value: read off the frame by
/// `read_topology`, or built from a description by `from_description`; it never changes,
/// a new reading makes a new one.
#[derive(Clone, PartialEq, Debug)]
pub struct CpuTopology {
    source: TopologySource,
    levels: Vec<CoreLevel>,
    units: Vec<UnitDescription>,
    permitted: UnitSet,
    units_bound: Option<u32>,
    quota: Option<CpuQuota>,
    units_allocated_elsewhere: Option<UnitSet>,
    domains: Vec<CacheDomain>,
    memory_nodes: u16,
    units_max: u32,
    hardware_threads_told: bool,
    capacity_source: CapacitySource,
    line_bytes: u32,
    page_bytes: u32,
    absent: Vec<AbsentFact>,
}

/// Reads the topology of the machine: what the process may use, by level of cores. Off the
/// frame only: it reads the system (kernel keys, files of the kernel, the library of the
/// platform). The cache line and the page are those the memory of the engine read once
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/021-core-suite-questions-pour-le-mainteneur-r.md` §13, point 4). What cannot be read is taken at its most cautious
/// value and recorded as absent, with its reason. Under Linux and Android, two cores whose
/// capacities (or highest frequencies) are within `same_level_ratio` of each other share a
/// level (`task.topology.same_level_ratio`); the other systems name their levels.
///
/// # Errors
///
/// `task.topology_invalid` when what the system gives cannot describe a machine.
pub fn read_topology(
    line_bytes: u32,
    page_bytes: u32,
    same_level_ratio: f64,
) -> Result<CpuTopology, TopologyError> {
    CpuTopology::build(
        &crate::system::describe_now(line_bytes, page_bytes, same_level_ratio),
        TopologySource::Read,
    )
}

/// A reader of the topology kept from one reading to the next, for the rereading of §3.15
/// (every `task.topology.reread_interval_ms`; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 15). When nothing the
/// topology is built from changed, it rebuilds nothing and gives back the topology it kept:
/// under Linux and Android it reads the structure of the processor (its cores, levels,
/// caches, nodes) again only when the list of online processors or the turbo changes, and
/// rebuilds the topology only when the mask or the quota changes too; under the Apple
/// systems, Windows and elsewhere, it reads the description again and rebuilds nothing when
/// it equals the last one.
#[derive(Debug, Default)]
pub struct TopologyReader {
    cache: crate::system::ReaderCache,
    kept: Option<CpuTopology>,
}

/// A reading of a `TopologyReader`: the topology it keeps, and whether this reading changed
/// it.
#[derive(Clone, Copy, Debug)]
pub struct Reread<'a> {
    /// The topology, kept by the reader until its next reading.
    pub topology: &'a CpuTopology,
    /// Whether this reading changed it: `false` when the system gave the same topology, or
    /// nothing was rebuilt.
    pub changed: bool,
}

impl TopologyReader {
    /// A reader that has read nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The topology of the last reading, when one succeeded.
    pub fn topology(&self) -> Option<&CpuTopology> {
        self.kept.as_ref()
    }

    /// Reads the topology of the machine, as `read_topology` does, from what this reader
    /// kept: when nothing it is built from changed, the kept topology, without copy nor
    /// rebuilding. Off the frame only.
    ///
    /// # Errors
    ///
    /// `task.topology_invalid` when what the system gives cannot describe a machine; the
    /// reader then keeps the last topology it read (`topology` still gives it, and the next
    /// reading that succeeds says it changed only if it differs: `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 5), and
    /// forgets what it kept of the system, to read it all at the next reading.
    pub fn read(
        &mut self,
        line_bytes: u32,
        page_bytes: u32,
        same_level_ratio: f64,
    ) -> Result<Reread<'_>, TopologyError> {
        let reading = crate::system::read_description(
            &mut self.cache,
            line_bytes,
            page_bytes,
            same_level_ratio,
            self.kept.take(),
        );
        self.take(reading)
    }

    /// Takes a reading of the system: keeps the topology it gives, or, when it cannot be
    /// built, the topology kept until now.
    fn take(
        &mut self,
        reading: crate::system::SystemReading<CpuTopology>,
    ) -> Result<Reread<'_>, TopologyError> {
        let (topology, changed) = match reading {
            crate::system::SystemReading::Unchanged(kept) => (kept, false),
            crate::system::SystemReading::Read { description, kept } => {
                match CpuTopology::build(&description, TopologySource::Read) {
                    Ok(topology) => {
                        let changed = !kept
                            .as_ref()
                            .is_some_and(|kept| kept.same_machine(&topology));
                        (topology, changed)
                    }
                    Err(error) => {
                        self.kept = kept;
                        self.cache = crate::system::ReaderCache::default();
                        return Err(error);
                    }
                }
            }
        };
        Ok(Reread {
            topology: self.kept.insert(topology),
            changed,
        })
    }
}

/// Refuses a description with `reason`.
fn invalid<T>(reason: &'static str) -> Result<T, TopologyError> {
    Err(TopologyError::Invalid { reason })
}

impl CpuTopology {
    /// The topology a description gives, for a test or for a machine played on this one
    /// (§3.21): built and checked as a reading is, without reading the system.
    ///
    /// # Errors
    ///
    /// `task.topology_invalid` when the description cannot be a machine.
    pub fn from_description(description: &TopologyDescription) -> Result<Self, TopologyError> {
        Self::build(description, TopologySource::Given)
    }

    /// Builds and checks a topology from a description.
    fn build(
        description: &TopologyDescription,
        source: TopologySource,
    ) -> Result<Self, TopologyError> {
        let level_count = description.levels.len();
        if level_count == 0 {
            return invalid("it has no level of cores");
        }
        if u8::try_from(level_count).is_err() {
            return invalid("it has more levels than a rank counts");
        }
        for level in &description.levels {
            if level.threads_per_core == 0 {
                return invalid("a level has cores of no hardware thread");
            }
            if level.cores_max < level.cores {
                return invalid("a level has more cores now than it may ever have");
            }
            if level.capacity.is_some_and(|c| !(c.is_finite() && c > 0.0)) {
                return invalid("a level has a capacity that is not a positive number");
            }
        }
        if description
            .quota
            .is_some_and(|q| q.runtime_us == 0 || q.period_us == 0)
        {
            return invalid("its quota gives no processor time");
        }
        let units = units_of(description)?;
        let capacities = ordered_capacities(description)?;
        let all: UnitSet = units.iter().map(|unit| unit.os_id).collect();
        let mut permitted = match &description.allowed {
            Some(allowed) => all.intersection(allowed),
            None => all.clone(),
        };
        if let Some(elsewhere) = &description.units_allocated_elsewhere {
            permitted = permitted.difference(elsewhere);
        }
        if permitted.is_empty() {
            return invalid("the process may use none of its units");
        }
        let mut levels = Vec::with_capacity(level_count);
        for (rank, (level, capacity)) in description.levels.iter().zip(capacities).enumerate() {
            let rank = t3dd_base::saturated_u8(rank);
            let mut cores: Vec<u32> = units
                .iter()
                .filter(|unit| unit.level == rank && permitted.contains(unit.os_id))
                .map(|unit| unit.core)
                .collect();
            let units_permitted = cores.len();
            cores.sort_unstable();
            cores.dedup();
            levels.push(CoreLevel {
                rank,
                label: level.label,
                capacity,
                cores_permitted: t3dd_base::saturated_u16(cores.len()),
                cores_max: level.cores_max,
                threads_per_core: level.threads_per_core,
                cores_per_l2: level.cores_per_l2,
                l1d_bytes: level.l1d_bytes,
                l2_bytes: level.l2_bytes,
                units_permitted: t3dd_base::saturated_u16(units_permitted),
            });
        }
        // The capacities relative to the fastest level in use: a process kept off the fastest
        // level measures its fast cores against the cores it has.
        let reference = levels
            .iter()
            .find(|level| level.in_use())
            .and_then(|level| level.capacity);
        for level in &mut levels {
            level.capacity = match (reference, level.capacity) {
                (Some(reference), Some(capacity)) => Some(capacity / reference),
                _ => None,
            };
        }
        let domains = domains_of(&description.domains, &all, &units)?;
        let mut nodes: Vec<u16> = domains.iter().map(|domain| domain.memory_node).collect();
        nodes.sort_unstable();
        nodes.dedup();
        let level_units_max: u32 = description
            .levels
            .iter()
            .map(|level| u32::from(level.cores_max) * u32::from(level.threads_per_core))
            .sum();
        let listed = t3dd_base::saturated_u32(units.len());
        let units_max = level_units_max
            .max(listed)
            .max(description.units_max.unwrap_or(0));
        Ok(Self {
            source,
            levels,
            units,
            permitted,
            units_bound: description.units_bound.filter(|&bound| bound > 0),
            quota: description.quota,
            units_allocated_elsewhere: description.units_allocated_elsewhere.clone(),
            domains,
            memory_nodes: t3dd_base::saturated_u16(nodes.len()).max(1),
            units_max,
            hardware_threads_told: description.hardware_threads_told,
            capacity_source: description.capacity_source,
            line_bytes: description.line_bytes,
            page_bytes: description.page_bytes,
            absent: description.absent.clone(),
        })
    }

    /// Where it comes from.
    pub fn source(&self) -> TopologySource {
        self.source
    }

    /// Whether `other` describes the same machine: every fact equal, wherever each came from
    /// (read, or given). The one comparison a rereading is judged by — its dry run and its
    /// application alike.
    pub fn same_machine(&self, other: &Self) -> bool {
        let Self {
            source: _,
            levels,
            units,
            permitted,
            units_bound,
            quota,
            units_allocated_elsewhere,
            domains,
            memory_nodes,
            units_max,
            hardware_threads_told,
            capacity_source,
            line_bytes,
            page_bytes,
            absent,
        } = self;
        *levels == other.levels
            && *units == other.units
            && *permitted == other.permitted
            && *units_bound == other.units_bound
            && *quota == other.quota
            && *units_allocated_elsewhere == other.units_allocated_elsewhere
            && *domains == other.domains
            && *memory_nodes == other.memory_nodes
            && *units_max == other.units_max
            && *hardware_threads_told == other.hardware_threads_told
            && *capacity_source == other.capacity_source
            && *line_bytes == other.line_bytes
            && *page_bytes == other.page_bytes
            && *absent == other.absent
    }

    /// The levels, from the fastest to the slowest.
    pub fn levels(&self) -> &[CoreLevel] {
        &self.levels
    }

    /// The units the process may use: the mask, the units allocated to another process
    /// taken out (`cpu.allowed_units` is its count).
    pub fn permitted_units(&self) -> &UnitSet {
        &self.permitted
    }

    /// The permitted units of the level of rank `rank`.
    pub fn permitted_units_of_level(&self, rank: u8) -> UnitSet {
        self.units
            .iter()
            .filter(|unit| unit.level == rank && self.permitted.contains(unit.os_id))
            .map(|unit| unit.os_id)
            .collect()
    }

    /// A count of units the system gives the process without saying which.
    pub fn units_bound(&self) -> Option<u32> {
        self.units_bound
    }

    /// The share of processor time given to the process (`cpu.quota`).
    pub fn quota(&self) -> Option<CpuQuota> {
        self.quota
    }

    /// The units allocated to another process, when known.
    pub fn units_allocated_elsewhere(&self) -> Option<&UnitSet> {
        self.units_allocated_elsewhere.as_ref()
    }

    /// The groups of units that share a last level of cache.
    pub fn domains(&self) -> &[CacheDomain] {
        &self.domains
    }

    /// The memory nodes: at least one.
    pub fn memory_nodes(&self) -> u16 {
        self.memory_nodes
    }

    /// The most units the process may ever see: the sum of the most units of each level,
    /// or more when the system lists more (cores that may come online). The places of the
    /// participants are reserved for it (§3.15).
    pub fn units_max(&self) -> u32 {
        self.units_max
    }

    /// Whether the hardware threads of a core are told apart from cores.
    pub fn hardware_threads_told(&self) -> bool {
        self.hardware_threads_told
    }

    /// How the levels were told apart.
    pub fn capacity_source(&self) -> CapacitySource {
        self.capacity_source
    }

    /// The cache line, in bytes.
    pub fn line_bytes(&self) -> u32 {
        self.line_bytes
    }

    /// The page, in bytes.
    pub fn page_bytes(&self) -> u32 {
        self.page_bytes
    }

    /// The facts that could not be known, each with its reason.
    pub fn absent_facts(&self) -> &[AbsentFact] {
        &self.absent
    }

    /// Why `fact` is absent, when it is.
    pub fn absent_reason(&self, fact: TopologyFact) -> Option<&'static str> {
        absent_reason_in(&self.absent, fact)
    }

    /// Whether every level the process may use has a capacity given by the system.
    pub fn capacities_given(&self) -> bool {
        self.used_levels().all(|level| level.capacity.is_some())
    }

    /// The count of levels with at least one core the process may use: the levels its
    /// threads can meet (a mask, or the cores allocated elsewhere, may close a level).
    pub fn levels_in_use(&self) -> u32 {
        t3dd_base::saturated_u32(self.used_levels().count())
    }

    /// The levels with at least one core the process may use, from the fastest.
    pub(crate) fn used_levels(&self) -> impl Iterator<Item = &CoreLevel> {
        self.levels.iter().filter(|level| level.in_use())
    }

    /// The units, permitted or not, with their level and their core.
    pub(crate) fn units(&self) -> &[UnitDescription] {
        &self.units
    }
}

/// The units of a description: those it lists, or numbered from its levels.
fn units_of(description: &TopologyDescription) -> Result<Vec<UnitDescription>, TopologyError> {
    if description.units.is_empty() {
        let mut units = Vec::new();
        let mut core: u32 = 0;
        let mut next: u32 = 0;
        for (rank, level) in description.levels.iter().enumerate() {
            let rank = t3dd_base::saturated_u8(rank);
            if level.cores == 0 {
                return invalid("a level has no core");
            }
            for _ in 0..level.cores {
                for _ in 0..level.threads_per_core {
                    let Ok(os_id) = u16::try_from(next) else {
                        return invalid("it has more units than a unit number counts");
                    };
                    units.push(UnitDescription {
                        os_id,
                        level: rank,
                        core,
                        memory_node: 0,
                    });
                    next += 1;
                }
                core += 1;
            }
        }
        return Ok(units);
    }
    let mut seen = UnitSet::new();
    let mut levels_seen = vec![false; description.levels.len()];
    for unit in &description.units {
        let Some(level_seen) = levels_seen.get_mut(usize::from(unit.level)) else {
            return invalid("a unit belongs to a level that is not described");
        };
        *level_seen = true;
        if seen.contains(unit.os_id) {
            return invalid("a unit is listed twice");
        }
        seen.insert(unit.os_id);
    }
    if levels_seen.contains(&false) {
        return invalid("a level has no unit");
    }
    Ok(description.units.clone())
}

/// The capacities as given, checked to go from the fastest to the slowest.
fn ordered_capacities(
    description: &TopologyDescription,
) -> Result<Vec<Option<f32>>, TopologyError> {
    let mut capacities = Vec::with_capacity(description.levels.len());
    let mut above: Option<f32> = None;
    for level in &description.levels {
        if let (Some(above), Some(capacity)) = (above, level.capacity)
            && capacity > above
        {
            return invalid("its levels are not given from the fastest to the slowest");
        }
        above = level.capacity.or(above);
        capacities.push(level.capacity);
    }
    Ok(capacities)
}

/// The domains of a description over the units `all`: those it gives, each over known
/// units and none sharing a unit, and one more for each memory node of the units none of
/// them holds, read in `units` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 6); one domain of each node of the units
/// when it gives none.
fn domains_of(
    described: &[DomainDescription],
    all: &UnitSet,
    units: &[UnitDescription],
) -> Result<Vec<CacheDomain>, TopologyError> {
    let mut domains = Vec::with_capacity(described.len() + 1);
    let mut covered = UnitSet::new();
    for domain in described {
        if domain.units.is_empty() {
            continue;
        }
        if !domain.units.difference(all).is_empty() {
            return invalid("a cache domain holds a unit that is not described");
        }
        if domain.units.meets(&covered) {
            return invalid("two cache domains share a unit");
        }
        covered.add_all(&domain.units);
        domains.push(CacheDomain {
            units: domain.units.clone(),
            last_level_bytes: domain.last_level_bytes,
            memory_node: domain.memory_node,
        });
    }
    // A unit outside every domain on its own node, not on the node of another domain.
    let mut nodes: Vec<(u16, u16)> = units
        .iter()
        .map(|unit| (unit.os_id, unit.memory_node))
        .collect();
    nodes.sort_unstable();
    let node_of = |unit: u16| {
        nodes
            .binary_search_by_key(&unit, |&(id, _)| id)
            .ok()
            .and_then(|at| nodes.get(at))
            .map_or(0, |&(_, node)| node)
    };
    let rest = all.difference(&covered);
    domains.extend(
        rest.parts_by_node(node_of)
            .into_iter()
            .map(|(memory_node, units)| CacheDomain {
                units,
                last_level_bytes: None,
                memory_node,
            }),
    );
    Ok(domains)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::description::LevelDescription;
    use crate::fixture::machine;

    const LINE: u32 = 64;
    const PAGE: u32 = 4096;

    fn eight_and_four() -> TopologyDescription {
        TopologyDescription::of_levels(
            vec![
                LevelDescription::cores("Performance", 8),
                LevelDescription::cores("Efficiency", 4),
            ],
            LINE,
            PAGE,
        )
    }

    #[test]
    fn the_same_machine_whatever_its_source() {
        let given = CpuTopology::build(&eight_and_four(), TopologySource::Given);
        let read = CpuTopology::build(&eight_and_four(), TopologySource::Read);
        let (Ok(given), Ok(read)) = (given, read) else {
            panic!("two topologies");
        };
        assert_ne!(given, read, "their sources differ");
        assert!(given.same_machine(&read), "the same machine");
        let mut smaller = eight_and_four();
        smaller.levels[1].cores = 2;
        let Ok(smaller) = CpuTopology::build(&smaller, TopologySource::Read) else {
            panic!("a topology");
        };
        assert!(!given.same_machine(&smaller), "another machine");
    }

    /// A reader that kept the same machine, marked given, says the reading changed nothing:
    /// the reading is judged by `same_machine`, never by the source (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 14).
    #[test]
    fn a_reader_that_kept_the_same_machine_given_says_unchanged() {
        let Ok(given) = CpuTopology::build(&eight_and_four(), TopologySource::Given) else {
            panic!("a topology");
        };
        let mut reader = TopologyReader::new();
        let reading = crate::system::SystemReading::Read {
            description: eight_and_four(),
            kept: Some(given),
        };
        let Ok(reread) = reader.take(reading) else {
            panic!("a reading");
        };
        assert!(!reread.changed, "the same machine read as a change");
    }

    #[test]
    fn a_unit_outside_every_domain_takes_its_own_node() {
        // Units 0 to 3 on node 0 in a domain; units 4 to 7, on node 1, in none.
        let mut description =
            TopologyDescription::of_levels(vec![LevelDescription::cores("cores", 8)], LINE, PAGE);
        description.units = (0..8_u16)
            .map(|os_id| UnitDescription {
                os_id,
                level: 0,
                core: u32::from(os_id),
                memory_node: u16::from(os_id >= 4),
            })
            .collect();
        description.domains = vec![DomainDescription {
            units: UnitSet::range(0, 4),
            last_level_bytes: Some(1 << 20),
            memory_node: 0,
        }];
        let topology = machine(&description, "a valid description");
        let domains = topology.domains();
        assert_eq!(domains.len(), 2);
        assert_eq!(domains[1].units, UnitSet::range(4, 4));
        assert_eq!(domains[1].memory_node, 1);
        assert_eq!(domains[1].last_level_bytes, None);
        assert_eq!(topology.memory_nodes(), 2);
        // No domain given: one of each node.
        description.domains.clear();
        let topology = machine(&description, "a valid description");
        let nodes: Vec<u16> = topology.domains().iter().map(|d| d.memory_node).collect();
        assert_eq!(nodes, [0, 1]);
    }

    #[test]
    fn a_failed_rereading_keeps_the_last_topology() {
        use crate::system::SystemReading;
        let mut reader = TopologyReader::new();
        let read = |reader: &mut TopologyReader, description: &TopologyDescription| {
            let kept = reader.kept.take();
            reader
                .take(SystemReading::Read {
                    description: description.clone(),
                    kept,
                })
                .map(|read| read.changed)
        };
        assert!(matches!(read(&mut reader, &eight_and_four()), Ok(true)));
        // A reading that cannot be a machine: refused, the last topology kept.
        let broken = TopologyDescription::of_levels(Vec::new(), LINE, PAGE);
        assert!(read(&mut reader, &broken).is_err());
        let Some(kept) = reader.topology() else {
            panic!("the last topology is kept");
        };
        assert_eq!(kept.levels().len(), 2);
        // The same machine read again: not changed.
        assert!(matches!(read(&mut reader, &eight_and_four()), Ok(false)));
    }

    #[test]
    fn a_description_builds_its_levels_and_units() {
        let topology = machine(&eight_and_four(), "a valid description");
        assert_eq!(topology.source(), TopologySource::Given);
        assert_eq!(topology.levels().len(), 2);
        assert_eq!(topology.levels()[0].label.as_str(), "performance");
        assert_eq!(topology.levels()[1].cores_permitted, 4);
        assert_eq!(topology.permitted_units().len(), 12);
        assert_eq!(topology.permitted_units_of_level(1).first(), Some(8));
        assert_eq!(topology.domains().len(), 1);
        assert_eq!(topology.memory_nodes(), 1);
        assert_eq!(topology.units_max(), 12);
        assert_eq!(TopologySource::Read.name(), "read");
    }

    #[test]
    fn a_mask_and_the_units_used_elsewhere_are_taken_out() {
        let mut description = eight_and_four();
        description.allowed = Some(UnitSet::range(0, 10));
        description.units_allocated_elsewhere = Some(UnitSet::of([0, 1]));
        let topology = machine(&description, "a valid description");
        assert_eq!(topology.permitted_units().len(), 8);
        assert_eq!(topology.levels()[0].cores_permitted, 6);
        assert_eq!(topology.levels()[1].units_permitted, 2);
    }

    #[test]
    fn what_cannot_be_a_machine_is_refused() {
        let refused =
            |description: &TopologyDescription| CpuTopology::from_description(description).is_err();
        assert!(refused(&TopologyDescription::of_levels(
            Vec::new(),
            LINE,
            PAGE
        )));
        let mut none_allowed = eight_and_four();
        none_allowed.allowed = Some(UnitSet::of([200]));
        assert!(refused(&none_allowed));
        let mut upside_down = eight_and_four();
        upside_down.levels[0].capacity = Some(400.0);
        upside_down.levels[1].capacity = Some(1024.0);
        assert!(refused(&upside_down));
        // Each level against the one before, not only against level 0.
        let unordered = TopologyDescription::of_levels(
            vec![
                LevelDescription::cores("big", 2).with_capacity(1.0),
                LevelDescription::cores("little", 2).with_capacity(0.3),
                LevelDescription::cores("middle", 2).with_capacity(0.5),
            ],
            LINE,
            PAGE,
        );
        assert!(refused(&unordered));
        let mut no_time = eight_and_four();
        no_time.quota = Some(CpuQuota {
            runtime_us: 0,
            period_us: 100_000,
        });
        assert!(refused(&no_time));
        let mut shared = eight_and_four();
        shared.domains = vec![
            DomainDescription {
                units: UnitSet::range(0, 8),
                last_level_bytes: None,
                memory_node: 0,
            },
            DomainDescription {
                units: UnitSet::range(7, 5),
                last_level_bytes: None,
                memory_node: 0,
            },
        ];
        assert!(refused(&shared));
        let mut zero_threads = eight_and_four();
        zero_threads.levels[1].threads_per_core = 0;
        assert!(refused(&zero_threads));
        let mut empty_level = eight_and_four();
        empty_level.levels[1].cores = 0;
        assert!(refused(&empty_level));
    }

    #[test]
    fn units_outside_every_domain_make_one_more() {
        let mut description = eight_and_four();
        description.domains = vec![DomainDescription {
            units: UnitSet::range(0, 8),
            last_level_bytes: Some(16 << 20),
            memory_node: 0,
        }];
        let topology = machine(&description, "a valid description");
        assert_eq!(topology.domains().len(), 2);
        assert_eq!(topology.domains()[1].units, UnitSet::range(8, 4));
        assert_eq!(topology.domains()[1].last_level_bytes, None);
    }
}
