//! What each system gives, in its own module (docs/design/ordonnanceur.md §3.23 point 10):
//! the topology, the energy state, the class of a thread posed and read back. Every module
//! reads through a library with a safe interface or a file of the kernel; nothing here
//! needs `unsafe`.

use crate::class::{ClassReport, ReadBack, ThreadClass};
use crate::description::{
    AbsentFact, LevelDescription, LevelLabel, TopologyDescription, TopologyFact,
};
use crate::energy::EnergyState;
use crate::error::TopologyError;

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod kernel_keys;

#[cfg(target_vendor = "apple")]
mod foundation;

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod posing;

#[cfg(any(target_os = "linux", target_os = "android", test))]
pub(crate) mod sysfs;

#[cfg(any(
    target_os = "windows",
    all(test, any(target_os = "macos", target_os = "linux"))
))]
mod processors;

/// The label of the one level of a machine whose levels are not read.
const ONE_LEVEL: &str = "all";

/// A machine of one level of every unit the process may use, as the standard library counts
/// them (`available_parallelism`: the mask and the quota under Linux); one unit when even
/// that is not given. `reason` says why the levels were not read.
pub(crate) fn one_level(
    line_bytes: u32,
    page_bytes: u32,
    reason: &'static str,
) -> TopologyDescription {
    let units = std::thread::available_parallelism()
        .ok()
        .and_then(|units| u16::try_from(units.get()).ok())
        .unwrap_or(1);
    let mut description = TopologyDescription::of_levels(
        vec![LevelDescription::cores(ONE_LEVEL, units)],
        line_bytes,
        page_bytes,
    );
    description.levels[0].label = LevelLabel::from_system_name(ONE_LEVEL);
    description.hardware_threads_told = false;
    description.absent = vec![
        AbsentFact {
            fact: TopologyFact::Levels,
            reason,
        },
        AbsentFact {
            fact: TopologyFact::HardwareThreads,
            reason,
        },
    ];
    description
}

// --- The topology ------------------------------------------------------------------------

/// The topology of an Apple system `sysctl` serves.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub(crate) fn read_description(line_bytes: u32, page_bytes: u32) -> TopologyDescription {
    kernel_keys::read_description(line_bytes, page_bytes)
}

/// Why Linux gives no list of its processors.
#[cfg(any(target_os = "linux", target_os = "android"))]
const NO_KERNEL_LIST: &str = "the kernel's list of online processors cannot be read: one level of every unit the process may use";

/// Why the mask is absent under Android.
#[cfg(target_os = "android")]
const ANDROID_MASK_UNREAD: &str = "no safe reading of the mask of the process is retained here: \
     the count of the standard library bounds the units";

/// Why the mask is absent when the library cannot read it under Linux.
#[cfg(target_os = "linux")]
const LINUX_MASK_UNREAD: &str =
    "the mask of the thread cannot be read: the count of the standard library bounds the units";

/// Why the quota is absent.
#[cfg(any(target_os = "linux", target_os = "android"))]
const QUOTA_UNREAD: &str = "the control groups of the process cannot be read: the count of the standard library bounds the units";

/// The count the standard library gives, as a bound.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn standard_count() -> Option<u32> {
    std::thread::available_parallelism()
        .ok()
        .and_then(|units| u32::try_from(units.get()).ok())
}

/// The topology under Linux and Android: the files of the kernel, the mask of the starting
/// thread (Linux, by `gdt-cpus`; read before the engine places any thread, it is the mask
/// the process inherited), the quota of the control groups.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn read_description(line_bytes: u32, page_bytes: u32) -> TopologyDescription {
    let Some(mut description) = sysfs::live::read_sample()
        .and_then(|sample| sysfs::describe(&sample, line_bytes, page_bytes))
    else {
        return one_level(line_bytes, page_bytes, NO_KERNEL_LIST);
    };
    #[cfg(target_os = "linux")]
    match gdt_cpus::current_affinity() {
        Ok(mask) => {
            description.allowed = Some(
                mask.iter()
                    .filter_map(|id| u16::try_from(id).ok())
                    .collect(),
            );
        }
        Err(_) => {
            description.units_bound = standard_count();
            description.absent.push(AbsentFact {
                fact: TopologyFact::AllowedMask,
                reason: LINUX_MASK_UNREAD,
            });
        }
    }
    #[cfg(target_os = "android")]
    {
        description.units_bound = standard_count();
        description.absent.push(AbsentFact {
            fact: TopologyFact::AllowedMask,
            reason: ANDROID_MASK_UNREAD,
        });
    }
    match sysfs::live::read_quota() {
        Ok(quota) => description.quota = quota,
        Err(()) => {
            description.units_bound = description.units_bound.or_else(standard_count);
            description.absent.push(AbsentFact {
                fact: TopologyFact::Quota,
                reason: QUOTA_UNREAD,
            });
        }
    }
    description
}

/// Why Windows gives no listing.
#[cfg(target_os = "windows")]
const NO_LISTING: &str =
    "the processors cannot be listed: one level of every unit the process may use";

/// The topology under Windows: the processors `gdt-cpus` lists, every group included.
#[cfg(target_os = "windows")]
pub(crate) fn read_description(line_bytes: u32, page_bytes: u32) -> TopologyDescription {
    match gdt_cpus::CpuInfo::detect() {
        Ok(info) => processors::describe(&info, line_bytes, page_bytes),
        Err(_) => {
            let mut description = one_level(line_bytes, page_bytes, NO_LISTING);
            description.absent.push(AbsentFact {
                fact: TopologyFact::UnitsAllocatedElsewhere,
                reason: processors::ALLOCATED_ELSEWHERE_UNREAD,
            });
            description
        }
    }
}

/// Why the levels are not read elsewhere.
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos",
    target_os = "linux",
    target_os = "android",
    target_os = "windows"
)))]
const LEVELS_UNREAD: &str =
    "this system gives no levels of cores to a program: one level of every unit it may use";

/// The topology elsewhere (watchOS, the browser, the consoles before their kit): one level.
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos",
    target_os = "linux",
    target_os = "android",
    target_os = "windows"
)))]
pub(crate) fn read_description(line_bytes: u32, page_bytes: u32) -> TopologyDescription {
    one_level(line_bytes, page_bytes, LEVELS_UNREAD)
}

// --- The energy state --------------------------------------------------------------------

/// The energy state of an Apple system.
#[cfg(target_vendor = "apple")]
pub(crate) fn read_energy() -> EnergyState {
    foundation::read_energy()
}

/// Why the low power mode is absent under Linux.
#[cfg(target_os = "linux")]
const LINUX_LOW_POWER_UNREAD: &str =
    "the kernel gives no low power mode of the system to a program";

/// Why the thermal state is absent under Linux.
#[cfg(target_os = "linux")]
const LINUX_THERMAL_UNREAD: &str = "the kernel lists no thermal zone with a temperature";

/// The most trip points of one thermal zone the reading looks for: the kernel numbers them
/// from 0 without gaps, and a zone has a handful.
#[cfg(target_os = "linux")]
const MOST_TRIP_POINTS: u32 = 32;

/// The thermal zones of the kernel.
#[cfg(target_os = "linux")]
fn read_thermal_zones() -> Vec<crate::energy::ThermalZone> {
    use std::fs;
    let Ok(entries) = fs::read_dir("/sys/class/thermal") else {
        return Vec::new();
    };
    let read = |path: std::path::PathBuf| fs::read_to_string(path).ok();
    let mut zones = Vec::new();
    for entry in entries.flatten() {
        if !entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with("thermal_zone"))
        {
            continue;
        }
        let path = entry.path();
        let mut zone = crate::energy::ThermalZone {
            temperature: read(path.join("temp")).and_then(|t| t.trim().parse().ok()),
            trips: Vec::new(),
        };
        for trip in 0..MOST_TRIP_POINTS {
            let (Some(kind), Some(at)) = (
                read(path.join(format!("trip_point_{trip}_type"))),
                read(path.join(format!("trip_point_{trip}_temp"))),
            ) else {
                break;
            };
            if let Ok(at) = at.trim().parse() {
                zone.trips.push((kind, at));
            }
        }
        zones.push(zone);
    }
    zones
}

/// The energy state under Linux: the thermal zones of the kernel; no low power mode.
#[cfg(target_os = "linux")]
pub(crate) fn read_energy() -> EnergyState {
    let thermal = crate::energy::linux_thermal_level(&read_thermal_zones());
    let mut absent = vec![AbsentFact {
        fact: TopologyFact::LowPowerMode,
        reason: LINUX_LOW_POWER_UNREAD,
    }];
    if thermal.is_none() {
        absent.push(AbsentFact {
            fact: TopologyFact::ThermalState,
            reason: LINUX_THERMAL_UNREAD,
        });
    }
    EnergyState {
        low_power: None,
        thermal,
        absent,
    }
}

/// Why the energy state is absent under Windows (§3.23 point 5).
#[cfg(target_os = "windows")]
pub(crate) const WINDOWS_ENERGY_UNREAD: &str = "Windows gives a program no thermal state, and \
     its effective power mode is read only without a safe interface: absent in this version (P2)";

/// Why the energy state is absent under Android.
#[cfg(target_os = "android")]
pub(crate) const ANDROID_ENERGY_UNREAD: &str =
    "Android gives its thermal state through its own interface: absent in this version (P7)";

/// Why the energy state is absent elsewhere.
#[cfg(not(any(
    target_vendor = "apple",
    target_os = "linux",
    target_os = "windows",
    target_os = "android"
)))]
pub(crate) const ENERGY_UNREAD: &str = "this system gives a program no energy state";

/// The energy state where it is not read: absent, and said.
#[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
pub(crate) fn read_energy() -> EnergyState {
    #[cfg(target_os = "windows")]
    let reason = WINDOWS_ENERGY_UNREAD;
    #[cfg(target_os = "android")]
    let reason = ANDROID_ENERGY_UNREAD;
    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    let reason = ENERGY_UNREAD;
    EnergyState::unread(reason)
}

// --- The classes of threads ------------------------------------------------------------------

/// Poses a class where `gdt-cpus` acts.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) fn apply_class(class: ThreadClass) -> Result<ClassReport, TopologyError> {
    posing::pose(class)
}

/// No library poses a class here in this version (iOS, iPadOS, tvOS, visionOS, watchOS,
/// Android, the browser): refused, and said.
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub(crate) fn apply_class(class: ThreadClass) -> Result<ClassReport, TopologyError> {
    Err(TopologyError::ClassRefused {
        class,
        refusal: crate::class::ClassRefusal::UnavailableOnPlatform,
    })
}

/// The class of the calling thread on an Apple system.
#[cfg(target_vendor = "apple")]
pub(crate) fn current_class() -> ReadBack {
    foundation::current_class()
}

/// Nothing reads a class back elsewhere: what was applied is what the report says.
#[cfg(not(target_vendor = "apple"))]
pub(crate) fn current_class() -> ReadBack {
    ReadBack::NotReadable
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::CpuTopology;

    #[test]
    fn one_level_holds_every_unit_and_says_why() {
        let description = one_level(64, 4096, "a reason");
        let Ok(topology) = CpuTopology::from_description(&description) else {
            panic!("one level is a machine");
        };
        assert_eq!(topology.levels().len(), 1);
        assert_eq!(topology.levels()[0].label.as_str(), "all");
        assert_eq!(
            topology.absent_reason(TopologyFact::Levels),
            Some("a reason")
        );
        assert!(!topology.hardware_threads_told());
    }
}
