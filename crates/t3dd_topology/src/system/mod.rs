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

/// What a reading of the system gives the reader.
#[derive(Debug)]
pub(crate) enum SystemReading {
    /// Nothing the topology is built from changed since the last reading: the reader's
    /// topology stands, nothing is rebuilt (amendment 3, point 15).
    Unchanged,
    /// A description to build.
    Read(TopologyDescription),
}

/// What a reader keeps from one reading to the next: under Linux and Android, the structure
/// read from the kernel and what the last topology was built from, so that a rereading (every
/// two seconds, §3.15) reads the structure again only when the online list or the turbo
/// changes, and rebuilds nothing when the mask and the quota did not change either.
#[derive(Debug, Default)]
pub(crate) struct ReaderCache {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    kernel: sysfs::KernelCache,
    /// Elsewhere, the last description read: the same one again builds nothing.
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    last: Option<TopologyDescription>,
}

/// `description`, unless the reader `kept` the topology of the same description, read last.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn unless_unchanged(
    cache: &mut ReaderCache,
    description: TopologyDescription,
    kept: bool,
) -> SystemReading {
    if kept && cache.last.as_ref() == Some(&description) {
        return SystemReading::Unchanged;
    }
    cache.last = Some(description.clone());
    SystemReading::Read(description)
}

/// The topology of an Apple system `sysctl` serves.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub(crate) fn read_description(
    cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
    kept: bool,
) -> SystemReading {
    let description = kernel_keys::read_description(line_bytes, page_bytes);
    unless_unchanged(cache, description, kept)
}

/// The count of units the standard library gives (`available_parallelism`: the mask and
/// the quota under Linux), as a bound.
fn standard_count() -> Option<u32> {
    std::thread::available_parallelism()
        .ok()
        .and_then(|units| u32::try_from(units.get()).ok())
}

/// The topology under Linux and Android: the files of the kernel (§3.23 points 1 and 2),
/// the mask of the main thread crossed with the cpuset (amendment 3, point 13), the quota of
/// the control groups; kept from one reading to the next (point 15).
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn read_description(
    cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
    kept: bool,
) -> SystemReading {
    sysfs::read_with(
        &sysfs::live::LiveKernel,
        &mut cache.kernel,
        line_bytes,
        page_bytes,
        kept,
    )
}

/// Why Windows gives no listing.
#[cfg(target_os = "windows")]
const NO_LISTING: &str =
    "the processors cannot be listed: one level of every unit the process may use";

/// The topology under Windows: the processors `gdt-cpus` lists, every group included.
#[cfg(target_os = "windows")]
pub(crate) fn read_description(
    cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
    kept: bool,
) -> SystemReading {
    let description = match gdt_cpus::CpuInfo::detect() {
        Ok(info) => processors::describe(&info, line_bytes, page_bytes),
        Err(_) => {
            let mut description = one_level(line_bytes, page_bytes, NO_LISTING);
            description.absent.push(AbsentFact {
                fact: TopologyFact::UnitsAllocatedElsewhere,
                reason: processors::ALLOCATED_ELSEWHERE_UNREAD,
            });
            description
        }
    };
    unless_unchanged(cache, description, kept)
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
    cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
    kept: bool,
) -> SystemReading {
    unless_unchanged(
        cache,
        one_level(line_bytes, page_bytes, LEVELS_UNREAD),
        kept,
    )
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

/// The folder of the thermal zones.
#[cfg(target_os = "linux")]
const THERMAL_ROOT: &str = "/sys/class/thermal";

/// The energy state under Linux: the profile of the platform for the low power mode, the
/// thermal zones of the kernel.
#[cfg(target_os = "linux")]
pub(crate) fn read_energy() -> EnergyState {
    let low_power =
        sysfs::live::read_platform_profile().map(|profile| sysfs::low_power_of_profile(&profile));
    let zones = crate::energy::thermal_zones_under(std::path::Path::new(THERMAL_ROOT));
    let thermal = crate::energy::linux_thermal_level(&zones);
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
