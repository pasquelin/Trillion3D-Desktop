//! The energy state of the machine (docs/design/ordonnanceur.md §3.23 point 5): the low
//! power mode and the thermal state, on a scale of our own where each system ranks its
//! levels. Read off the frame, at the rereading of the topology.

use crate::description::{AbsentFact, TopologyFact};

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
        self.absent
            .iter()
            .find(|absent| absent.fact == fact)
            .map(|absent| absent.reason)
    }
}

/// Reads the energy state of the machine: under the Apple systems, `NSProcessInfo`; under
/// Linux, the thermal zones of the kernel (designed, not measured); under Windows and
/// Android, absent in this version, and said. Off the frame.
pub fn read_energy_state() -> EnergyState {
    crate::system::read_energy()
}

/// A thermal zone of the Linux kernel: its temperature and its trip points, in thousandths
/// of a degree.
#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Debug, Default)]
pub(crate) struct ThermalZone {
    /// The temperature (`temp`).
    pub(crate) temperature: Option<i64>,
    /// Each trip point: its type (`passive`, `active`, `hot`, `critical`) and temperature.
    pub(crate) trips: Vec<(String, i64)>,
}

/// The thermal level of the Linux zones (§3.23 point 5): `hot` when a zone reached a
/// `passive` trip point, `overheat` when one reached a `hot` or `critical` one, `cool`
/// otherwise (Linux gives no `warm`); `None` when no zone has a temperature.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn linux_thermal_level(zones: &[ThermalZone]) -> Option<ThermalLevel> {
    let mut level: Option<ThermalLevel> = None;
    for zone in zones {
        let Some(temperature) = zone.temperature else {
            continue;
        };
        let mut reached = ThermalLevel::Cool;
        for (kind, trip) in &zone.trips {
            if temperature < *trip {
                continue;
            }
            let at = match kind.trim() {
                "hot" | "critical" => ThermalLevel::Overheat,
                "passive" => ThermalLevel::Hot,
                _ => ThermalLevel::Cool,
            };
            reached = reached.max(at);
        }
        level = Some(level.map_or(reached, |seen| seen.max(reached)));
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_levels_of_each_system_land_on_our_scale() {
        assert_eq!(ThermalLevel::from_apple_state(0), ThermalLevel::Cool);
        assert_eq!(ThermalLevel::from_apple_state(1), ThermalLevel::Warm);
        assert_eq!(ThermalLevel::from_apple_state(2), ThermalLevel::Hot);
        assert_eq!(ThermalLevel::from_apple_state(3), ThermalLevel::Overheat);
        assert_eq!(ThermalLevel::from_apple_state(9), ThermalLevel::Overheat);
        assert_eq!(ThermalLevel::Hot.name(), "hot");
        let zone = |temperature, trips: &[(&str, i64)]| ThermalZone {
            temperature: Some(temperature),
            trips: trips.iter().map(|&(k, t)| (k.to_owned(), t)).collect(),
        };
        let trips = [
            ("active", 50_000),
            ("passive", 80_000),
            ("critical", 100_000),
        ];
        assert_eq!(linux_thermal_level(&[]), None);
        assert_eq!(
            linux_thermal_level(&[zone(60_000, &trips)]),
            Some(ThermalLevel::Cool)
        );
        assert_eq!(
            linux_thermal_level(&[zone(85_000, &trips)]),
            Some(ThermalLevel::Hot)
        );
        assert_eq!(
            linux_thermal_level(&[zone(40_000, &trips), zone(101_000, &trips)]),
            Some(ThermalLevel::Overheat)
        );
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
