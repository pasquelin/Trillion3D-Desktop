//! What each system gives, in its own module (docs/design/ordonnanceur.md §3.23 point 10):
//! the topology, the energy state, the class of a thread posed and read back. Every module
//! reads through a library with a safe interface or a file of the kernel; nothing here
//! needs `unsafe`.

use crate::class::{ClassReport, ReadBack, ThreadClass};
use crate::description::{AbsentFact, LevelDescription, TopologyDescription, TopologyFact};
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

#[cfg(any(target_os = "android", test))]
mod niceness;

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
    let units = standard_count()
        .and_then(|units| u16::try_from(units).ok())
        .unwrap_or(1);
    let mut description = TopologyDescription::of_levels(
        vec![LevelDescription::cores(ONE_LEVEL, units)],
        line_bytes,
        page_bytes,
    );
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

/// What a reader keeps from one reading to the next: under Linux and Android, the structure
/// read from the kernel, with the list of online processors it was read for, so that a
/// rereading reads the structure again only when that list changes (§3.15: a rereading every
/// two seconds).
#[derive(Debug, Default)]
pub(crate) struct ReaderCache {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    structure: Option<(String, TopologyDescription)>,
}

/// The topology of an Apple system `sysctl` serves.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub(crate) fn read_description(
    _cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
) -> TopologyDescription {
    kernel_keys::read_description(line_bytes, page_bytes)
}

/// Why Linux gives no list of its processors.
#[cfg(any(target_os = "linux", target_os = "android"))]
const NO_KERNEL_LIST: &str = "the kernel's list of online processors cannot be read: one level of every unit the process may use";

/// Why the mask is absent.
#[cfg(any(target_os = "linux", target_os = "android"))]
const MASK_UNREAD: &str =
    "the mask of the process cannot be read: the count of the standard library bounds the units";

/// Why the quota is absent.
#[cfg(any(target_os = "linux", target_os = "android"))]
const QUOTA_UNREAD: &str = "the control groups of the process cannot be read: the count of the standard library bounds the units";

/// The count of units the standard library gives (`available_parallelism`: the mask and
/// the quota under Linux), as a bound.
fn standard_count() -> Option<u32> {
    std::thread::available_parallelism()
        .ok()
        .and_then(|units| u32::try_from(units.get()).ok())
}

/// The topology under Linux and Android: the files of the kernel, read again only when the
/// list of online processors changed since the last reading; the mask of the process (by
/// `rustix`, amendment 3, point 4); the quota of the control groups.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn read_description(
    cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
) -> TopologyDescription {
    let Some(online) = sysfs::live::read_online() else {
        cache.structure = None;
        return one_level(line_bytes, page_bytes, NO_KERNEL_LIST);
    };
    let structure = match cache.structure.take() {
        Some((seen, structure)) if seen == online => Some(structure),
        _ => sysfs::live::read_sample(online.clone())
            .and_then(|sample| sysfs::describe(&sample, line_bytes, page_bytes)),
    };
    let Some(structure) = structure else {
        return one_level(line_bytes, page_bytes, NO_KERNEL_LIST);
    };
    let mut description = structure.clone();
    cache.structure = Some((online, structure));
    description.line_bytes = line_bytes;
    description.page_bytes = page_bytes;
    match sysfs::live::read_mask() {
        Some(mask) => description.allowed = Some(mask),
        None => {
            description.units_bound = standard_count();
            description.absent.push(AbsentFact {
                fact: TopologyFact::AllowedMask,
                reason: MASK_UNREAD,
            });
        }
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
pub(crate) fn read_description(
    _cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
) -> TopologyDescription {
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
pub(crate) fn read_description(
    _cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
) -> TopologyDescription {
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
const LINUX_LOW_POWER_UNREAD: &str = "the machine has no readable platform profile \
     (/sys/firmware/acpi/platform_profile): no low power mode is read";

/// Why the thermal state is absent under Linux.
#[cfg(target_os = "linux")]
const LINUX_THERMAL_UNREAD: &str = "the kernel lists no thermal zone with a temperature";

/// The most trip points of one thermal zone the reading looks for: the kernel numbers them
/// from 0 without gaps, and a zone has a handful.
#[cfg(target_os = "linux")]
const MOST_TRIP_POINTS: u32 = 32;

/// The folder of the thermal zones.
#[cfg(target_os = "linux")]
const THERMAL_ROOT: &str = "/sys/class/thermal";

/// The trip points of `zone` a cooling device is bound to: what its files
/// `cdev<m>_trip_point` hold, but `-1` (bound to none) and what does not read.
#[cfg(target_os = "linux")]
fn bound_points(zone: &std::path::Path) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(zone) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            entry.file_name().to_str().is_some_and(|name| {
                name.strip_prefix("cdev")
                    .and_then(|rest| rest.strip_suffix("_trip_point"))
                    .is_some_and(|digits| {
                        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                    })
            })
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .filter_map(|text| text.trim().parse::<u32>().ok())
        .collect()
}

/// The thermal zones of the kernel.
#[cfg(target_os = "linux")]
fn read_thermal_zones() -> Vec<crate::energy::ThermalZone> {
    use std::fs;
    let Ok(entries) = fs::read_dir(THERMAL_ROOT) else {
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
            bound: Vec::new(),
        };
        for number in 0..MOST_TRIP_POINTS {
            let (Some(kind), Some(at)) = (
                read(path.join(format!("trip_point_{number}_type"))),
                read(path.join(format!("trip_point_{number}_temp"))),
            ) else {
                break;
            };
            if let Ok(temperature) = at.trim().parse() {
                zone.trips.push(crate::energy::ThermalTrip {
                    number,
                    kind,
                    temperature,
                });
            }
        }
        // The bindings count only for the enabled passive points: a zone without one (the
        // package zone of Intel) lists no folder of cooling devices, every rereading.
        if zone.trips.iter().any(crate::energy::ThermalTrip::enabled_passive) {
            zone.bound = bound_points(&path);
        }
        zones.push(zone);
    }
    zones
}

/// The energy state under Linux: the profile of the platform for the low power mode, the
/// thermal zones of the kernel.
#[cfg(target_os = "linux")]
pub(crate) fn read_energy() -> EnergyState {
    let low_power =
        sysfs::live::read_platform_profile().map(|profile| sysfs::low_power_of_profile(&profile));
    let thermal = crate::energy::linux_thermal_level(&read_thermal_zones());
    let mut absent = Vec::new();
    if low_power.is_none() {
        absent.push(AbsentFact {
            fact: TopologyFact::LowPowerMode,
            reason: LINUX_LOW_POWER_UNREAD,
        });
    }
    if thermal.is_none() {
        absent.push(AbsentFact {
            fact: TopologyFact::ThermalState,
            reason: LINUX_THERMAL_UNREAD,
        });
    }
    EnergyState {
        low_power,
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

/// Poses a class under Android, by the niceness of the thread.
#[cfg(target_os = "android")]
pub(crate) fn apply_class(class: ThreadClass) -> Result<ClassReport, TopologyError> {
    niceness::live::pose(class)
}

/// No safe way poses a class here in this version (iOS, iPadOS, tvOS, visionOS, watchOS:
/// a call to the system without a safe interface, DEC-083 file in P7; the browser): refused,
/// and said.
#[cfg(not(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows",
    target_os = "android"
)))]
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

/// The class of the calling thread under Android, by its niceness.
#[cfg(target_os = "android")]
pub(crate) fn current_class() -> ReadBack {
    niceness::live::current()
}

/// Nothing reads a class back elsewhere: what was applied is what the report says.
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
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
