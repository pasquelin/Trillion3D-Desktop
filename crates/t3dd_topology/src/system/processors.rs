//! Windows: the topology `gdt-cpus` lists (§3.3, §3.23 point 2), every group of processors
//! included: each processor with its core and the kind its efficiency class gives (a rank,
//! not a capacity), the caches of each kind, the last level caches. The mask a thread reads
//! holds one group only: every listed processor is taken as permitted (the default since
//! Windows 11 and Windows Server 2022). The memory nodes are those the library reads
//! (amendment 3, point 7). The processors allocated to another process and the energy state
//! are not read in this version, and said. Designed, not measured; built and played on a
//! listing in the tests of every system `gdt-cpus` serves.

use gdt_cpus::{CoreKind, CpuInfo};

use crate::description::{
    AbsentFact, CapacitySource, DomainDescription, LevelDescription, LevelLabel,
    TopologyDescription, TopologyFact, UnitDescription,
};
use crate::units::UnitSet;

/// The kinds of cores, from the fastest to the slowest, with the label of their level.
const KINDS: [(CoreKind, &str); 4] = [
    (CoreKind::Performance, "performance"),
    (CoreKind::Efficiency, "efficiency"),
    (CoreKind::LpEfficiency, "low_power_efficiency"),
    (CoreKind::Unknown, "unknown"),
];

/// Why the units allocated elsewhere are absent (§3.23 point 2).
pub(crate) const ALLOCATED_ELSEWHERE_UNREAD: &str = "the flags of the processor sets that \
     say a processor is allocated to another process are read only by calls without a safe \
     interface: every listed processor is taken; the boundary crate of Windows reads them (P2)";
/// Why the mask is absent.
const MASK_UNREAD: &str = "the mask of a thread holds one group of 64 processors: every \
     listed processor is taken as permitted (the default since Windows 11)";
/// Why the capacity is absent.
const CAPACITY_UNREAD: &str = "the system gives a rank of efficiency for each core, not a capacity";
/// Why the domains are absent.
const NO_LAST_CACHE: &str = "the system announces no last level cache: one domain of every unit";

/// The description of the processors `info` lists.
pub(crate) fn describe(info: &CpuInfo, line_bytes: u32, page_bytes: u32) -> TopologyDescription {
    let present: Vec<(usize, CoreKind, &str)> = KINDS
        .iter()
        .filter(|(kind, _)| info.lps.iter().any(|lp| lp.kind == *kind))
        .enumerate()
        .map(|(rank, &(kind, label))| (rank, kind, label))
        .collect();
    let rank_of = |kind: CoreKind| -> u8 {
        let rank = present
            .iter()
            .find(|(_, k, _)| *k == kind)
            .map_or(0, |(rank, ..)| *rank);
        u8::try_from(rank).unwrap_or(u8::MAX)
    };
    let units: Vec<UnitDescription> = info
        .lps
        .iter()
        .map(|lp| UnitDescription {
            os_id: lp.os_id,
            level: rank_of(lp.kind),
            core: u32::from(lp.core),
        })
        .collect();
    let mut levels = Vec::with_capacity(present.len());
    for &(_, kind, label) in &present {
        let mut cores: Vec<u16> = info
            .lps
            .iter()
            .filter(|lp| lp.kind == kind)
            .map(|lp| lp.core)
            .collect();
        let unit_count = cores.len();
        cores.sort_unstable();
        cores.dedup();
        let core_count = u16::try_from(cores.len()).unwrap_or(u16::MAX);
        let threads = u8::try_from(unit_count.div_ceil(cores.len().max(1)))
            .unwrap_or(1)
            .max(1);
        let l2 = info.l2[kind.index()];
        levels.push(LevelDescription {
            label: LevelLabel::from_system_name(label),
            capacity: None,
            cores: core_count,
            cores_max: core_count,
            threads_per_core: threads,
            cores_per_l2: l2.shared_by / u16::from(threads),
            l1d_bytes: u32::try_from(info.l1d[kind.index()].size_bytes).unwrap_or(0),
            l2_bytes: l2.size_bytes,
        });
    }
    // The memory node of each unit, as the library reads it (amendment 3, point 7), by unit:
    // found by halving.
    let mut nodes: Vec<(u16, u16)> = info
        .lps
        .iter()
        .map(|lp| (lp.os_id, u16::from(lp.numa_node)))
        .collect();
    nodes.sort_unstable();
    // Each last cache cut by memory node (a cache over two nodes, as a processor split in
    // clusters of its memory gives, is two domains); with no last cache announced, a domain
    // of each node.
    let caches: Vec<(UnitSet, Option<u64>)> = info
        .l3_domains
        .iter()
        .map(|domain| {
            let units: UnitSet = domain
                .mask
                .iter()
                .filter_map(|id| u16::try_from(id).ok())
                .collect();
            (units, (domain.size_bytes > 0).then_some(domain.size_bytes))
        })
        .collect();
    let no_last_cache = caches.is_empty();
    let caches = if no_last_cache {
        vec![(
            nodes.iter().map(|&(unit, _)| unit).collect::<UnitSet>(),
            None,
        )]
    } else {
        caches
    };
    let mut domains: Vec<DomainDescription> = Vec::with_capacity(caches.len());
    for (units, last_level_bytes) in caches {
        let mut by_node: Vec<(u16, UnitSet)> = Vec::new();
        for unit in units.iter() {
            let node = nodes
                .binary_search_by_key(&unit, |&(id, _)| id)
                .ok()
                .and_then(|at| nodes.get(at))
                .map_or(0, |&(_, node)| node);
            match by_node.iter_mut().find(|(seen, _)| *seen == node) {
                Some((_, part)) => part.insert(unit),
                None => by_node.push((node, UnitSet::of([unit]))),
            }
        }
        by_node.sort_unstable_by_key(|(node, _)| *node);
        domains.extend(
            by_node
                .into_iter()
                .map(|(memory_node, units)| DomainDescription {
                    units,
                    last_level_bytes,
                    memory_node,
                }),
        );
    }
    let mut description = TopologyDescription::of_levels(levels, line_bytes, page_bytes);
    description.units = units;
    description.capacity_source = if present.len() > 1 {
        CapacitySource::CoreType
    } else {
        CapacitySource::NamesOnly
    };
    let mut absent = vec![
        AbsentFact {
            fact: TopologyFact::LevelCapacity,
            reason: CAPACITY_UNREAD,
        },
        AbsentFact {
            fact: TopologyFact::AllowedMask,
            reason: MASK_UNREAD,
        },
        AbsentFact {
            fact: TopologyFact::UnitsAllocatedElsewhere,
            reason: ALLOCATED_ELSEWHERE_UNREAD,
        },
    ];
    if no_last_cache {
        absent.push(AbsentFact {
            fact: TopologyFact::CacheDomains,
            reason: NO_LAST_CACHE,
        });
    }
    description.domains = domains;
    description.absent = absent;
    description
}

#[cfg(test)]
mod tests {
    use gdt_cpus::{AffinityMask, CacheInfo, CpuFeatures, L3Domain, Lp, Vendor};

    use super::*;
    use crate::topology::CpuTopology;

    /// A processor of a listing.
    fn lp(os_id: u16, core: u16, kind: CoreKind, smt_index: u8) -> Lp {
        Lp {
            os_id,
            core,
            socket: 0,
            l3_domain: 0,
            l2_domain: Lp::NO_L2,
            numa_node: 0,
            kind,
            smt_index,
            perf_hint: 0,
            cpu_part: 0,
        }
    }

    /// A hybrid listing: 6 large cores of 2 threads, 8 small cores of 1, one last cache.
    fn listing() -> CpuInfo {
        let mut lps = Vec::new();
        for core in 0..6_u16 {
            lps.push(lp(core * 2, core, CoreKind::Performance, 0));
            lps.push(lp(core * 2 + 1, core, CoreKind::Performance, 1));
        }
        for core in 6..14_u16 {
            lps.push(lp(core + 6, core, CoreKind::Efficiency, 0));
        }
        let mut mask = AffinityMask::empty();
        for id in 0..20 {
            mask.add(id);
        }
        let cache = |size_bytes, shared_by| CacheInfo {
            size_bytes,
            line_bytes: 64,
            shared_by,
        };
        CpuInfo {
            lps,
            core_count: 14,
            socket_count: 1,
            numa_node_count: 1,
            kind_core_counts: [6, 8, 0, 0],
            l3_domains: vec![L3Domain {
                size_bytes: 24 << 20,
                mask,
                core_count: 14,
            }],
            l2_domains: Vec::new(),
            l1d: [
                cache(48 << 10, 2),
                cache(32 << 10, 1),
                CacheInfo::default(),
                CacheInfo::default(),
            ],
            l1i: [CacheInfo::default(); 4],
            l2: [
                cache(1280 << 10, 2),
                cache(2 << 20, 4),
                CacheInfo::default(),
                CacheInfo::default(),
            ],
            vendor: Vendor::Unknown,
            model_name: String::new(),
            features: CpuFeatures::default(),
        }
    }

    #[test]
    fn a_listing_of_windows_gives_its_levels_and_its_absent_facts() {
        let description = describe(&listing(), 64, 4096);
        let Ok(topology) = CpuTopology::from_description(&description) else {
            panic!("the listing is a machine");
        };
        let levels = topology.levels();
        assert_eq!(levels.len(), 2);
        assert_eq!(levels[0].label.as_str(), "performance");
        assert_eq!(
            (levels[0].cores_permitted, levels[0].threads_per_core),
            (6, 2)
        );
        assert_eq!((levels[1].cores_permitted, levels[1].cores_per_l2), (8, 4));
        assert_eq!(levels[1].l2_bytes, 2 << 20);
        assert_eq!(topology.capacity_source(), CapacitySource::CoreType);
        assert_eq!(topology.domains().len(), 1);
        assert_eq!(topology.domains()[0].last_level_bytes, Some(24 << 20));
        assert_eq!(topology.permitted_units().len(), 20);
        assert!(topology.absent_reason(TopologyFact::MemoryNodes).is_none());
        for fact in [
            TopologyFact::UnitsAllocatedElsewhere,
            TopologyFact::AllowedMask,
            TopologyFact::LevelCapacity,
        ] {
            assert!(topology.absent_reason(fact).is_some(), "{}", fact.name());
        }
    }

    #[test]
    fn the_memory_nodes_of_windows_come_from_the_library() {
        // Two last caches, the small cores on a second node.
        let mut info = listing();
        for lp in &mut info.lps {
            if lp.kind == CoreKind::Efficiency {
                lp.numa_node = 1;
            }
        }
        info.numa_node_count = 2;
        let (mut large, mut small) = (AffinityMask::empty(), AffinityMask::empty());
        for lp in &info.lps {
            let mask = if lp.kind == CoreKind::Performance {
                &mut large
            } else {
                &mut small
            };
            mask.add(usize::from(lp.os_id));
        }
        info.l3_domains = vec![
            L3Domain {
                size_bytes: 16 << 20,
                mask: large,
                core_count: 6,
            },
            L3Domain {
                size_bytes: 8 << 20,
                mask: small,
                core_count: 8,
            },
        ];
        let Ok(topology) = CpuTopology::from_description(&describe(&info, 64, 4096)) else {
            panic!("the listing is a machine");
        };
        assert_eq!(topology.memory_nodes(), 2);
        assert_eq!(topology.domains()[1].memory_node, 1);
        // No last cache announced: a domain of each node.
        info.l3_domains.clear();
        let Ok(topology) = CpuTopology::from_description(&describe(&info, 64, 4096)) else {
            panic!("the listing is a machine");
        };
        assert_eq!((topology.domains().len(), topology.memory_nodes()), (2, 2));
        assert!(topology.absent_reason(TopologyFact::CacheDomains).is_some());
    }

    #[test]
    fn a_last_cache_over_two_nodes_is_two_domains() {
        // One last cache over every unit, its memory split in two clusters: units 0 to 9 on
        // node 0, the rest on node 1.
        let mut info = listing();
        for lp in &mut info.lps {
            lp.numa_node = u8::from(lp.os_id >= 10);
        }
        info.numa_node_count = 2;
        let Ok(topology) = CpuTopology::from_description(&describe(&info, 64, 4096)) else {
            panic!("the listing is a machine");
        };
        let domains = topology.domains();
        assert_eq!(domains.len(), 2);
        assert_eq!(domains[0].units, UnitSet::range(0, 10));
        assert_eq!((domains[0].memory_node, domains[1].memory_node), (0, 1));
        assert_eq!(domains[1].last_level_bytes, Some(24 << 20));
        assert_eq!(topology.memory_nodes(), 2);
    }
}
