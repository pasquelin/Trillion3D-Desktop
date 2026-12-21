//! The energy state of the machine (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/007-ordonnanceur-seconde-passe-domaines-curs-inega.md §3.23 point 5): the low
//! power mode and the thermal state, on a scale of our own where each system ranks its
//! levels. Read off the frame, at the rereading of the topology.

use crate::description::{AbsentFact, TopologyFact, absent_reason_in};

/// How hot the machine is, on the engine's scale: each system ranks its own levels here,
/// and a level a system does not give reads as the level below.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ThermalLevel {
    /// Nothing bridles.
    Cool,
    /// The system may start to bridle, without visible harm.
    Warm,
    /// The system bridles: the game must lighten.
    Hot,
    /// The system does everything it can to cool down.
    Overheat,
}

impl ThermalLevel {
    /// The name of the level, as the fact `power.thermal_state` writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cool => "cool",
            Self::Warm => "warm",
            Self::Hot => "hot",
            Self::Overheat => "overheat",
        }
    }

    /// The level of a thermal state of the Apple systems (`NSProcessInfo.thermalState`):
    /// nominal, fair, serious, critical; an unknown state reads as the highest it passes.
    pub const fn from_apple_state(state: isize) -> Self {
        match state {
            ..=0 => Self::Cool,
            1 => Self::Warm,
            2 => Self::Hot,
            _ => Self::Overheat,
        }
    }
}

/// The low power mode and the thermal state, each absent where the system does not give
/// it, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EnergyState {
    /// Whether the low power mode of the system is on (`power.low_power_mode`).
    pub low_power: Option<bool>,
    /// The thermal state (`power.thermal_state`).
    pub thermal: Option<ThermalLevel>,
    /// The reason of each absent fact.
    pub absent: Vec<AbsentFact>,
}

impl EnergyState {
    /// A state where the system gives neither fact, for `reason`.
    pub fn unread(reason: &'static str) -> Self {
        Self {
            low_power: None,
            thermal: None,
            absent: vec![
                AbsentFact {
                    fact: TopologyFact::LowPowerMode,
                    reason,
                },
                AbsentFact {
                    fact: TopologyFact::ThermalState,
                    reason,
                },
            ],
        }
    }

    /// Why `fact` is absent, when it is.
    pub fn absent_reason(&self, fact: TopologyFact) -> Option<&'static str> {
        absent_reason_in(&self.absent, fact)
    }
}

/// Reads the energy state of the machine: under the Apple systems, `NSProcessInfo`; under
/// Linux, the thermal zones of the kernel (designed, not measured); under Windows and
/// Android, absent in this version, and said. Off the frame.
pub fn read_energy_state() -> EnergyState {
    crate::system::read_energy()
}

/// A trip point of a thermal zone of the Linux kernel.
#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Debug, Default)]
pub(crate) struct ThermalTrip {
    /// Its number (`trip_point_<number>_…`).
    pub(crate) number: u32,
    /// Its kind: `passive`, `active`, `hot`, `critical`.
    pub(crate) kind: String,
    /// Its temperature, in thousandths of a degree.
    pub(crate) temperature: i64,
}

#[cfg(any(target_os = "linux", test))]
impl ThermalTrip {
    /// Whether it is enabled: a point at 0 or under never is (the package zone of Intel
    /// writes such passive points).
    pub(crate) fn enabled(&self) -> bool {
        self.temperature > 0
    }

    /// Whether it is an enabled point of the kind `passive`.
    pub(crate) fn enabled_passive(&self) -> bool {
        self.enabled() && self.kind.trim() == PASSIVE
    }
}

/// A thermal zone of the Linux kernel: its temperature and its trip points, in thousandths
/// of a degree, and the trip points a cooling device is bound to (`cdev<m>_trip_point`).
#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Debug, Default)]
pub(crate) struct ThermalZone {
    /// The temperature (`temp`).
    pub(crate) temperature: Option<i64>,
    /// The trip points.
    pub(crate) trips: Vec<ThermalTrip>,
    /// The numbers of the trip points a cooling device is bound to.
    pub(crate) bound: Vec<u32>,
}

/// Fixed (standard): absolute zero in thousandths of a degree Celsius, the unit the kernel
/// writes a temperature in (0 K is −273.15 °C by the definition of the scale); the kernel
/// writes a temperature it does not have under it (`-274000`), never a reading.
#[cfg(any(target_os = "linux", test))]
const ABSOLUTE_ZERO: i64 = -273_150;

/// The kind of trip point where the system starts to slow the machine down to cool it.
#[cfg(any(target_os = "linux", test))]
const PASSIVE: &str = "passive";

/// The thermal level of the Linux zones (§3.23 point 5), on the rule of the benches
/// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` and `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`): a trip point at 0 or under is disabled, and never
/// reached (the package zone of Intel writes such passive points); a zone counts for `hot`
/// only when the system cools it, a cooling device being bound to one of its passive points
/// at least, and it is then compared to its lowest passive point, bound or not (the passive
/// points of a zone without a bound device are thresholds of alert); a `hot` or `critical`
/// point reached gives `overheat`; `cool` otherwise (Linux gives no `warm`). `None` when no
/// zone has a temperature.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn linux_thermal_level(zones: &[ThermalZone]) -> Option<ThermalLevel> {
    let mut level: Option<ThermalLevel> = None;
    for zone in zones {
        let Some(temperature) = zone.temperature.filter(|&t| t >= ABSOLUTE_ZERO) else {
            continue;
        };
        let passive = || zone.trips.iter().filter(|trip| trip.enabled_passive());
        let cooled = passive().any(|trip| zone.bound.contains(&trip.number));
        let lowest_passive = passive().map(|trip| trip.temperature).min();
        let mut reached = ThermalLevel::Cool;
        if cooled && lowest_passive.is_some_and(|point| temperature >= point) {
            reached = ThermalLevel::Hot;
        }
        let overheating = zone.trips.iter().any(|trip| {
            trip.enabled()
                && matches!(trip.kind.trim(), "hot" | "critical")
                && temperature >= trip.temperature
        });
        if overheating {
            reached = ThermalLevel::Overheat;
        }
        level = Some(level.map_or(reached, |seen| seen.max(reached)));
    }
    level
}

/// The trip points of the zone in `zone` a cooling device is bound to: what its files
/// `cdev<m>_trip_point` hold, but `-1` (bound to none) and what does not read.
#[cfg(any(target_os = "linux", test))]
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
        .filter_map(|entry| crate::system::sysfs::read_file(&entry.path()))
        .filter_map(|text| text.trim().parse::<u32>().ok())
        .collect()
}

/// The thermal zones of the kernel under `root` (`/sys/class/thermal`): each zone's
/// temperature and trip points. The points are read in order until the kind of one is
/// missing; a point whose temperature does not read is left out, the next ones still read.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn thermal_zones_under(root: &std::path::Path) -> Vec<ThermalZone> {
    use crate::system::sysfs::read_file as read;
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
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
        let mut zone = ThermalZone {
            temperature: read(&path.join("temp")).and_then(|t| t.trim().parse().ok()),
            trips: Vec::new(),
            bound: Vec::new(),
        };
        // The kernel numbers the trip points of a zone from 0, without gaps: the reading
        // stops at the first that is missing.
        for number in 0..=u32::MAX {
            let Some(kind) = read(&path.join(format!("trip_point_{number}_type"))) else {
                break;
            };
            let temperature = read(&path.join(format!("trip_point_{number}_temp")))
                .and_then(|text| text.trim().parse().ok());
            if let Some(temperature) = temperature {
                zone.trips.push(ThermalTrip {
                    number,
                    kind,
                    temperature,
                });
            }
        }
        // The bindings count only for the enabled passive points: a zone without one (the
        // package zone of Intel) lists no folder of cooling devices, every rereading.
        if zone.trips.iter().any(ThermalTrip::enabled_passive) {
            zone.bound = bound_points(&path);
        }
        zones.push(zone);
    }
    zones
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zone at `temperature`, its points `(number, kind, temperature)`, the points bound.
    fn zone(temperature: i64, trips: &[(u32, &str, i64)], bound: &[u32]) -> ThermalZone {
        ThermalZone {
            temperature: Some(temperature),
            trips: trips
                .iter()
                .map(|&(number, kind, temperature)| ThermalTrip {
                    number,
                    kind: format!("{kind}\n"),
                    temperature,
                })
                .collect(),
            bound: bound.to_vec(),
        }
    }

    #[test]
    fn the_levels_of_each_system_land_on_our_scale() {
        assert_eq!(ThermalLevel::from_apple_state(0), ThermalLevel::Cool);
        assert_eq!(ThermalLevel::from_apple_state(1), ThermalLevel::Warm);
        assert_eq!(ThermalLevel::from_apple_state(2), ThermalLevel::Hot);
        assert_eq!(ThermalLevel::from_apple_state(3), ThermalLevel::Overheat);
        assert_eq!(ThermalLevel::from_apple_state(9), ThermalLevel::Overheat);
        assert_eq!(ThermalLevel::Hot.name(), "hot");
        let trips = [
            (0, "active", 50_000),
            (1, "passive", 80_000),
            (2, "critical", 100_000),
        ];
        assert_eq!(linux_thermal_level(&[]), None);
        assert_eq!(
            linux_thermal_level(&[zone(60_000, &trips, &[1])]),
            Some(ThermalLevel::Cool)
        );
        assert_eq!(
            linux_thermal_level(&[zone(85_000, &trips, &[1])]),
            Some(ThermalLevel::Hot)
        );
        assert_eq!(
            linux_thermal_level(&[zone(40_000, &trips, &[1]), zone(101_000, &trips, &[1])]),
            Some(ThermalLevel::Overheat)
        );
    }

    #[test]
    fn disabled_and_unbound_points_are_never_reached() {
        // The package zone of an Intel processor: passive points at 0 and under absolute
        // zero, no cooling device bound; a cold machine reads cool.
        let package = zone(45_000, &[(0, "passive", 0), (1, "passive", -274_000)], &[]);
        assert_eq!(linux_thermal_level(&[package]), Some(ThermalLevel::Cool));
        // A passive point no device is bound to is a threshold of alert, not a bridle.
        let alert = zone(90_000, &[(0, "passive", 80_000)], &[]);
        assert_eq!(linux_thermal_level(&[alert]), Some(ThermalLevel::Cool));
        // A zone cooled at its second passive point counts from its first, unbound.
        let regulated = zone(
            72_000,
            &[(0, "passive", 70_000), (1, "passive", 85_000)],
            &[1],
        );
        assert_eq!(linux_thermal_level(&[regulated]), Some(ThermalLevel::Hot));
        // A temperature under absolute zero is not a reading.
        let unread = zone(-274_000, &[(0, "critical", 100_000)], &[]);
        assert_eq!(linux_thermal_level(&[unread]), None);
    }

    #[test]
    fn an_unreadable_trip_point_is_skipped_not_an_end() {
        let tree = crate::fixture::Tree::new("thermal");
        // Point 0 does not read; point 1, passive and bound, still counts.
        tree.write("thermal_zone0/temp", "72000\n");
        tree.write("thermal_zone0/type", "acpitz\n");
        tree.write("thermal_zone0/trip_point_0_type", "passive\n");
        tree.write("thermal_zone0/trip_point_0_temp", "unreadable\n");
        tree.write("thermal_zone0/trip_point_1_type", "passive\n");
        tree.write("thermal_zone0/trip_point_1_temp", "70000\n");
        tree.write("thermal_zone0/cdev0_trip_point", "1\n");
        // A point whose kind is missing ends the list: point 1 of this zone is never read.
        tree.write("thermal_zone1/temp", "99000\n");
        tree.write("thermal_zone1/trip_point_0_type", "active\n");
        tree.write("thermal_zone1/trip_point_0_temp", "50000\n");
        tree.write("thermal_zone1/trip_point_2_type", "critical\n");
        tree.write("thermal_zone1/trip_point_2_temp", "90000\n");
        tree.write("cooling_device0/type", "Processor\n");
        let mut zones = thermal_zones_under(tree.root());
        zones.sort_by_key(|zone| zone.temperature);
        assert_eq!(zones.len(), 2);
        let numbers: Vec<u32> = zones[0].trips.iter().map(|trip| trip.number).collect();
        assert_eq!(numbers, [1]);
        assert_eq!(zones[0].bound, [1]);
        assert_eq!(zones[1].trips.len(), 1);
        assert_eq!(linux_thermal_level(&zones[..1]), Some(ThermalLevel::Hot));
        assert_eq!(linux_thermal_level(&zones), Some(ThermalLevel::Hot));
        assert!(thermal_zones_under(&tree.root().join("absent")).is_empty());
    }

    #[test]
    fn an_unread_state_keeps_its_reasons() {
        let state = EnergyState::unread("no reading here");
        assert_eq!(state.low_power, None);
        assert_eq!(
            state.absent_reason(TopologyFact::ThermalState),
            Some("no reading here")
        );
    }
}
