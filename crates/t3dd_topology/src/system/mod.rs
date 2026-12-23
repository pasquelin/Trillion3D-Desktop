//! What each system gives, in its own module (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/007-ordonnanceur-seconde-passe-domaines-curs-inega.md §3.23 point 10):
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
    let units = t3dd_base::processing_units_seen()
        .and_then(|units| u16::try_from(units).ok())
        .unwrap_or(1);
    one_level_of(units, line_bytes, page_bytes, reason)
}

/// A machine of one level of `units` units. `reason` says why the levels were not read.
fn one_level_of(
    units: u16,
    line_bytes: u32,
    page_bytes: u32,
    reason: &'static str,
) -> TopologyDescription {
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

/// Adds to `domains` the domains of one last cache of `bytes` over `units`, cut by memory
/// node (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 15), `node_of` the node of a unit: a cache over two nodes (a
/// processor whose memory is split in clusters) is two domains, each taking the size of the
/// cache in proportion to its units; a share that rounds to nothing is not given.
#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    target_os = "android",
    test
))]
pub(crate) fn push_cut_by_node(
    domains: &mut Vec<crate::description::DomainDescription>,
    units: &crate::units::UnitSet,
    bytes: Option<u64>,
    node_of: impl Fn(u16) -> u16,
) {
    let parts = units.parts_by_node(node_of);
    let whole = u128::from(units.len().max(1));
    domains.extend(parts.into_iter().map(|(memory_node, part)| {
        // The size × the units of the part ÷ the units of the cache, rounded down, in whole
        // numbers: never above the size.
        let last_level_bytes = bytes
            .and_then(|bytes| {
                u64::try_from(u128::from(bytes) * u128::from(part.len()) / whole).ok()
            })
            .filter(|&share| share > 0);
        crate::description::DomainDescription {
            units: part,
            last_level_bytes,
            memory_node,
        }
    }));
}

/// What a reading of the system gives the reader, which handed it the topology it kept,
/// `K`: given back either way.
#[derive(Debug)]
pub(crate) enum SystemReading<K> {
    /// Nothing the topology is built from changed since the last reading: the kept topology
    /// stands, nothing is rebuilt (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 15). Only given with a kept topology.
    Unchanged(K),
    /// A description to build, and the topology kept until now, when there was one.
    Read {
        /// What the system gives.
        description: TopologyDescription,
        /// The topology kept until now.
        kept: Option<K>,
    },
}

/// What a reader keeps from one reading to the next (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 15): under Linux
/// and Android, the structure read from the kernel and what the last topology was built
/// from, so that a rereading (every two seconds, §3.15) reads the structure again only when
/// the online list or the turbo changes, and rebuilds nothing when the mask and the quota did
/// not change either; elsewhere, the last description read, so that the same one again
/// rebuilds nothing.
#[derive(Debug, Default)]
pub(crate) struct ReaderCache {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    kernel: sysfs::KernelCache,
    #[cfg(any(not(any(target_os = "linux", target_os = "android")), test))]
    last: Option<TopologyDescription>,
}

/// `description`, unless the reader `kept` the topology of the same description, read last.
#[cfg(any(not(any(target_os = "linux", target_os = "android")), test))]
fn unless_unchanged<K>(
    cache: &mut ReaderCache,
    description: TopologyDescription,
    kept: Option<K>,
) -> SystemReading<K> {
    let kept = match kept {
        Some(kept) if cache.last.as_ref() == Some(&description) => {
            return SystemReading::Unchanged(kept);
        }
        other => other,
    };
    cache.last = Some(description.clone());
    SystemReading::Read { description, kept }
}

/// The topology of the machine, read again with what `cache` kept: under Linux and Android,
/// the files of the kernel (§3.23 points 1 and 2), the mask of the main thread crossed with
/// the cpuset (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 13) and the quota of the control groups.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn read_description<K>(
    cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
    same_level_ratio: f64,
    kept: Option<K>,
) -> SystemReading<K> {
    sysfs::read_with(
        &sysfs::live::LiveKernel,
        &mut cache.kernel,
        line_bytes,
        page_bytes,
        same_level_ratio,
        kept,
    )
}

/// The topology of the machine, read again with what `cache` kept: elsewhere, the
/// description read, compared with the last one.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub(crate) fn read_description<K>(
    cache: &mut ReaderCache,
    line_bytes: u32,
    page_bytes: u32,
    same_level_ratio: f64,
    kept: Option<K>,
) -> SystemReading<K> {
    unless_unchanged(
        cache,
        describe_now(line_bytes, page_bytes, same_level_ratio),
        kept,
    )
}

/// The topology of an Apple system `sysctl` serves, read once.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub(crate) fn describe_now(
    line_bytes: u32,
    page_bytes: u32,
    _same_level_ratio: f64,
) -> TopologyDescription {
    // The system names the levels itself: no ratio tells them apart.
    kernel_keys::read_description(line_bytes, page_bytes)
}

/// The topology under Linux and Android, read once, keeping nothing.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn describe_now(
    line_bytes: u32,
    page_bytes: u32,
    same_level_ratio: f64,
) -> TopologyDescription {
    sysfs::read_once(
        &sysfs::live::LiveKernel,
        line_bytes,
        page_bytes,
        same_level_ratio,
    )
}

/// Why Windows gives no listing.
#[cfg(target_os = "windows")]
const NO_LISTING: &str =
    "the processors cannot be listed: one level of every unit the process may use";

/// The topology under Windows, read once: the processors `gdt-cpus` lists, every group
/// included.
#[cfg(target_os = "windows")]
pub(crate) fn describe_now(
    line_bytes: u32,
    page_bytes: u32,
    _same_level_ratio: f64,
) -> TopologyDescription {
    // The system gives the kind of each processor: no ratio tells the levels apart.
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
pub(crate) fn describe_now(
    line_bytes: u32,
    page_bytes: u32,
    _same_level_ratio: f64,
) -> TopologyDescription {
    /// Why the levels are not read elsewhere.
    const LEVELS_UNREAD: &str =
        "this system gives no levels of cores to a program: one level of every unit it may use";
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

/// The folder of the thermal zones.
#[cfg(target_os = "linux")]
const THERMAL_ROOT: &str = "/sys/class/thermal";

/// The energy state under Linux: the profile of the platform for the low power mode, the
/// thermal zones of the kernel.
#[cfg(target_os = "linux")]
pub(crate) fn read_energy() -> EnergyState {
    let low_power = sysfs::live::read_platform_profile()
        .map(|(profile, choices)| sysfs::low_power_of_profile(&profile, choices.as_deref()));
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

/// The first read of the class of the calling thread, where `gdt-cpus` poses it.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) fn ready_class_read_back() {
    posing::ready();
}

/// Elsewhere no read back follows a pose that the read would keep anything for: under Android
/// the niceness is read without keeping anything, and no other system poses a class here.
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub(crate) fn ready_class_read_back() {}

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

    #[test]
    fn an_equal_description_rebuilds_nothing() {
        let mut cache = ReaderCache::default();
        let description = one_level(64, 4096, "a reason");
        // Nothing kept: read, whatever the cache holds.
        let first = unless_unchanged(&mut cache, description.clone(), None::<u32>);
        assert!(matches!(first, SystemReading::Read { kept: None, .. }));
        // The same description, a topology kept: unchanged, the kept one given back.
        let again = unless_unchanged(&mut cache, description.clone(), Some(7_u32));
        assert!(matches!(again, SystemReading::Unchanged(7)));
        // Another description: read again, the kept one given back with it.
        let other = one_level(128, 4096, "a reason");
        let SystemReading::Read {
            description: read,
            kept: Some(7),
        } = unless_unchanged(&mut cache, other.clone(), Some(7_u32))
        else {
            panic!("another description is built");
        };
        assert_eq!(read, other);
        // And it is the last one now.
        assert!(matches!(
            unless_unchanged(&mut cache, other, Some(8_u32)),
            SystemReading::Unchanged(8)
        ));
    }

    #[test]
    fn one_level_holds_every_unit_and_says_why() {
        let description = one_level(64, 4096, "a reason");
        let topology = crate::fixture::machine(&description, "one level is a machine");
        assert_eq!(topology.levels().len(), 1);
        assert_eq!(topology.levels()[0].label.as_str(), "all");
        assert_eq!(
            topology.absent_reason(TopologyFact::Levels),
            Some("a reason")
        );
        assert!(!topology.hardware_threads_told());
    }
}
