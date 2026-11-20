//! The levels of cores of the Apple systems `sysctl` builds for (macOS, iOS and iPadOS,
//! tvOS, visionOS), read by the kernel keys of each level (spec 6.9: the keys of a level,
//! never the unqualified ones). iOS, iPadOS, tvOS and visionOS: designed, not measured.

use sysctl::{Ctl, CtlValue, Sysctl};

use crate::description::{
    AbsentFact, CapacitySource, DomainDescription, LevelDescription, LevelLabel,
    TopologyDescription, TopologyFact,
};
use crate::units::UnitSet;

/// The key of the count of levels.
const LEVELS_KEY: &str = "hw.nperflevels";

/// Why the capacity of the levels is absent here.
const NO_CAPACITY: &str =
    "the system gives the order and the names of its levels of cores, not their capacity";

/// Why the levels are absent when their keys are missing.
const NO_LEVEL_KEYS: &str = "the keys of the levels of cores are missing (a processor without \
     levels, or a virtual machine): one level of every unit the process may use";

/// The value of an integer kernel key, whatever width the kernel gives it.
fn integer_of(value: &CtlValue) -> Option<u64> {
    match *value {
        CtlValue::Int(v) | CtlValue::S32(v) => u64::try_from(v).ok(),
        CtlValue::Uint(v) | CtlValue::U32(v) => Some(u64::from(v)),
        CtlValue::Long(v) | CtlValue::S64(v) => u64::try_from(v).ok(),
        CtlValue::Ulong(v) | CtlValue::U64(v) => Some(v),
        CtlValue::U16(v) => Some(u64::from(v)),
        CtlValue::U8(v) => Some(u64::from(v)),
        CtlValue::S16(v) => u64::try_from(v).ok(),
        CtlValue::S8(v) => u64::try_from(v).ok(),
        _ => None,
    }
}

/// An integer kernel key, when present.
fn integer_key(name: &str) -> Option<u64> {
    let value = Ctl::new(name).ok()?.value().ok()?;
    integer_of(&value)
}

/// A text kernel key, when present.
fn text_key(name: &str) -> Option<String> {
    match Ctl::new(name).ok()?.value().ok()? {
        CtlValue::String(text) => Some(text),
        _ => None,
    }
}

/// A key of level `rank`.
fn level_key(rank: u64, key: &str) -> String {
    format!("hw.perflevel{rank}.{key}")
}

/// One level read from its keys; `None` when its count of units is missing.
fn read_level(rank: u64) -> Option<LevelDescription> {
    let at = |key: &str| integer_key(&level_key(rank, key));
    let logical = u16::try_from(at("logicalcpu")?).ok()?;
    let physical = at("physicalcpu")
        .and_then(|v| u16::try_from(v).ok())
        .filter(|&cores| cores > 0)
        .unwrap_or(logical);
    let physical_max = at("physicalcpu_max")
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(physical)
        .max(physical);
    let threads = u8::try_from(logical.div_ceil(physical.max(1)))
        .unwrap_or(1)
        .max(1);
    let label = text_key(&level_key(rank, "name")).map_or_else(
        || LevelLabel::ranked(u8::try_from(rank).unwrap_or(u8::MAX)),
        |name| LevelLabel::from_system_name(&name),
    );
    let units_per_l2 = at("cpusperl2")
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(0);
    Some(LevelDescription {
        label,
        capacity: None,
        cores: physical,
        cores_max: physical_max,
        threads_per_core: threads,
        cores_per_l2: units_per_l2 / u16::from(threads),
        l1d_bytes: at("l1dcachesize")
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0),
        l2_bytes: at("l2cachesize").unwrap_or(0),
    })
}

/// The topology of the levels, every unit numbered in the order of the levels (no number of
/// a core means anything here: no pinning exists, spec 6.9); a domain for each group of
/// cores sharing a cache of the second level; one memory node. `None` when the keys of the
/// levels are missing.
fn read_levels(line_bytes: u32, page_bytes: u32) -> Option<TopologyDescription> {
    let count = integer_key(LEVELS_KEY).filter(|&count| count > 0)?;
    let mut levels = Vec::new();
    for rank in 0..count {
        levels.push(read_level(rank)?);
    }
    let mut domains = Vec::new();
    let mut first: u16 = 0;
    for level in &levels {
        let units = level
            .cores
            .saturating_mul(u16::from(level.threads_per_core));
        let per_domain = level
            .cores_per_l2
            .saturating_mul(u16::from(level.threads_per_core));
        let per_domain = if per_domain == 0 { units } else { per_domain };
        let mut start = 0;
        while start < units {
            let count = per_domain.min(units - start);
            domains.push(DomainDescription {
                units: UnitSet::range(first.saturating_add(start), count),
                last_level_bytes: (level.l2_bytes > 0).then_some(level.l2_bytes),
                memory_node: 0,
            });
            start += count;
        }
        first = first.saturating_add(units);
    }
    let mut description = TopologyDescription::of_levels(levels, line_bytes, page_bytes);
    description.domains = domains;
    description.capacity_source = CapacitySource::NamesOnly;
    description.units_bound = std::thread::available_parallelism()
        .ok()
        .and_then(|units| u32::try_from(units.get()).ok());
    description.absent.push(AbsentFact {
        fact: TopologyFact::LevelCapacity,
        reason: NO_CAPACITY,
    });
    Some(description)
}

/// The topology of the machine; one level of every unit when the keys are missing.
pub(crate) fn read_description(line_bytes: u32, page_bytes: u32) -> TopologyDescription {
    read_levels(line_bytes, page_bytes)
        .unwrap_or_else(|| super::one_level(line_bytes, page_bytes, NO_LEVEL_KEYS))
}
