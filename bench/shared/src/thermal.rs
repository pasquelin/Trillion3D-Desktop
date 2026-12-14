//! The thermal pressure of the machine: whether its heat holds it back. Read where the system
//! gives it, never supposed (DEC-148):
//!
//! - macOS: the level the system publishes (`com.apple.system.thermalpressurelevel`, read by
//!   `notifyutil`), 0 nominal to 4. A reading that fails gives no level, and the machine is
//!   not at rest, as it always was there;
//! - Linux and Android: each thermal zone of `/sys/class/thermal`, its temperature against
//!   the lowest of its `passive` trip points, where the system starts to slow the machine
//!   down to cool it.
//!   Only the zones the system cools count: those with a cooling device bound to one of
//!   their passive points at least (a file `cdev<m>_trip_point` of the zone names the point);
//!   such a zone is compared to its lowest passive point, bound or not (the regulator of
//!   power of Linux on ARM starts at a first point no device is bound to). The package zone
//!   of Intel gives passive points that are thresholds of alert, with no device bound to any.
//!   A zone at or over its point puts the machine under pressure (level 1); none, nominal (0).
//!   A machine with no zone the system cools is not read; one whose zones the system cools
//!   have no temperature that reads failed its reading, and is not at rest;
//! - Windows and every other system: not read.
//!
//! A pressure not read never makes a machine "not at rest": the result says it was not read,
//! and on which system, and the run goes on.

/// The program that reads the level of thermal pressure macOS publishes, as a literal: its
/// constant and the words that say how the level is read, made at compile time (`concat!`), take
/// it.
macro_rules! notify_program {
    () => {
        "notifyutil"
    };
}
/// The option of that program that reads a notification once, as a literal (the same two).
macro_rules! get_option {
    () => {
        "-g"
    };
}
/// The name of that level, among the notifications of the system, as a literal (the same two).
macro_rules! level_name {
    () => {
        "com.apple.system.thermalpressurelevel"
    };
}
/// The program that reads the level of thermal pressure macOS publishes.
const NOTIFY_PROGRAM: &str = notify_program!();

/// The command that reads that level once: the program, then the name of the level.
fn level_command() -> std::process::Command {
    let mut command = std::process::Command::new(NOTIFY_PROGRAM);
    command.args([get_option!(), level_name!()]);
    command
}

/// The level of thermal pressure macOS publishes, read at once by `notifyutil` (0: nominal);
/// `None` where it cannot be read: off macOS, the program is not found. The reading of the
/// conditions of a run, for a measured program that reads it between its series.
pub fn notified_thermal_level() -> Option<u64> {
    let out = level_command().output().ok()?;
    level_of(&String::from_utf8_lossy(&out.stdout))
}

/// The level in what `notifyutil` prints (`<name> <level>`): its last word; none when it
/// prints something else.
fn level_of(printed: &str) -> Option<u64> {
    printed.split_whitespace().last()?.parse().ok()
}

/// What a reading of the thermal pressure gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pressure {
    /// The level read, 0 nominal; `None` when it was not read, or its reading failed.
    pub level: Option<u64>,
    /// Why the system gives no reading, naming the system; `None` when it gives one, read or
    /// failed.
    pub unread: Option<String>,
    /// How it is read here.
    pub read_with: &'static str,
    /// On Linux, each zone with a passive point the system cools at: its name, its kind, its
    /// temperature (or that it did not read) and that point.
    pub zones: Option<Vec<String>>,
}

/// A reading started: on macOS, the program that reads it runs beside the other readings of
/// the conditions; elsewhere, it is read already.
pub(crate) struct Pending(platform::Started);

/// Starts reading the thermal pressure.
pub(crate) fn start() -> Pending {
    Pending(platform::start())
}

impl Pending {
    /// The pressure read.
    pub(crate) fn finish(self) -> Pressure {
        platform::finish(self.0)
    }
}

/// A pressure the system does not give: `why`, said for this system.
#[cfg(any(not(target_os = "macos"), test))]
fn not_read(why: &str, read_with: &'static str, zones: Option<Vec<String>>) -> Pressure {
    Pressure {
        level: None,
        unread: Some(format!("not read on {}: {why}", std::env::consts::OS)),
        read_with,
        zones,
    }
}

#[cfg(target_os = "macos")]
mod platform {
    //! macOS publishes its level of thermal pressure under a name of its notifications.

    use super::{NOTIFY_PROGRAM, Pressure, level_command};
    use std::process::Child;
    /// How it is read here.
    const READ_WITH: &str = concat!(notify_program!(), " ", get_option!(), " ", level_name!());

    pub(super) type Started = Result<Child, String>;

    pub(super) fn start() -> Started {
        crate::start(NOTIFY_PROGRAM, &mut level_command())
    }

    /// The level: the last word of what the program prints (`<name> <level>`); none when it
    /// fails or prints something else.
    pub(super) fn finish(started: Started) -> Pressure {
        Pressure {
            level: crate::collect(NOTIFY_PROGRAM, started)
                .ok()
                .and_then(|text| super::level_of(&text)),
            unread: None,
            read_with: READ_WITH,
            zones: None,
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod platform {
    //! Linux gives its thermal zones in its folder of devices: read there ([`super::sysfs`]).

    use super::Pressure;
    use std::path::Path;

    pub(super) type Started = Pressure;

    pub(super) fn start() -> Started {
        super::sysfs::pressure_under(Path::new(crate::DEVICES_ROOT))
    }

    pub(super) fn finish(read: Started) -> Pressure {
        read
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
mod platform {
    //! This library does not read the thermal pressure on this system.

    use super::Pressure;

    /// How it is read here: it is not.
    const READ_WITH: &str = "not read on this system";

    pub(super) type Started = Pressure;

    pub(super) fn start() -> Started {
        super::not_read(
            "this library reads no thermal pressure here",
            READ_WITH,
            None,
        )
    }

    pub(super) fn finish(read: Started) -> Pressure {
        read
    }
}

/// The thermal pressure as Linux gives it under its folder of devices (`/sys`): each zone
/// `class/thermal/thermal_zone<n>` the system cools, a cooling device being bound to one of
/// its trip points of the kind `passive` at least (`trip_point_<k>_type`; `cdev<m>_trip_point`
/// holds `k`), its temperature (`temp`) compared to the lowest of its passive points, bound or
/// not (`trip_point_<k>_temp`), both in thousandths of a degree Celsius. No zone the system
/// cools: the pressure is not read. Zones it cools, none of whose temperatures reads: the
/// reading failed, and the machine is not at rest, as when a reading fails on macOS.
///
/// Built for the tests on every system: they read a folder of devices made by hand.
#[cfg(any(target_os = "linux", target_os = "android", test))]
mod sysfs {
    use super::{Pressure, not_read};
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// Fixed (format): the level of a machine whose zones are all under their passive points,
    /// nominal, on the scale of the setting (`T3DD_BENCH_THERMAL_PRESSURE_LIMIT`, the scale of
    /// macOS, 0 to 4).
    const NOMINAL: u64 = 0;

    /// Fixed (format): the level a thermal zone at its passive point gives, the first level over
    /// [`NOMINAL`] on the scale of the setting, the system slowing the machine down to cool it.
    const UNDER_PRESSURE: u64 = 1;

    /// Where the thermal zones are listed, under the folder of devices.
    const ZONES: &str = "class/thermal";
    /// The name of a zone, before its number.
    const ZONE_PREFIX: &str = "thermal_zone";
    /// The temperature of a zone.
    const TEMPERATURE: &str = "temp";
    /// The kind of a zone (`cpu-thermal`, `acpitz`…), written beside its reading.
    const KIND: &str = "type";
    /// The name of a trip point of a zone, before its number.
    const TRIP_PREFIX: &str = "trip_point_";
    /// The file of a trip point that holds its kind, after its number.
    const TRIP_KIND_SUFFIX: &str = "_type";
    /// The file of a trip point that holds its temperature, after its number.
    const TRIP_TEMPERATURE_SUFFIX: &str = "_temp";
    /// The kind of trip point at which the system slows the machine down to cool it.
    const PASSIVE: &str = "passive";
    /// The name of the binding of a cooling device to a zone, before its number: the file
    /// `cdev<m>_trip_point`, read only, holds the trip point the device is bound to, `-1` when
    /// it is bound to none (Linux, `Documentation/driver-api/thermal/sysfs-api.rst`). A zone
    /// with no device bound to any of its passive points cools nothing: its points are
    /// thresholds of alert (`x86_pkg_temp`, `int340x`, `iwlwifi`), whatever its temperature;
    /// the zones of the hardware tree (ARM, Android) and `acpitz` bind theirs.
    const BINDING_PREFIX: &str = "cdev";
    /// The file of a binding that holds its trip point, after its number.
    const BINDING_SUFFIX: &str = "_trip_point";
    /// Fixed (math): absolute zero, in thousandths of a degree Celsius: Linux writes a
    /// temperature it does not have under it (`-274000`), never a reading.
    const ABSOLUTE_ZERO: i64 = -273_150;
    /// How the pressure is read here.
    const READ_WITH: &str = "/sys/class/thermal/thermal_zone<n> with a cooling device bound to \
                             a passive trip point: temp against the lowest passive trip point \
                             (trip_point_<k>_type, trip_point_<k>_temp, cdev<m>_trip_point)";

    /// The pressure read under `root`, the folder of devices.
    pub(super) fn pressure_under(root: &Path) -> Pressure {
        let mut zones_read = Vec::new();
        // The highest level of the zones whose temperature reads; `None` while none has.
        let mut level: Option<u64> = None;
        for (number, zone) in zones(&root.join(ZONES)) {
            let Some(passive) = lowest_passive_point(&zone) else {
                continue;
            };
            let kind = fs::read_to_string(zone.join(KIND)).unwrap_or_default();
            let kind = match kind.trim() {
                "" => String::new(),
                named => format!(" ({named})"),
            };
            let Some(temperature) = temperature(&zone.join(TEMPERATURE)) else {
                zones_read.push(format!(
                    "{ZONE_PREFIX}{number}{kind}: temperature not read, passive at {passive} m°C"
                ));
                continue;
            };
            let at_passive = temperature >= passive;
            level = level.max(Some(if at_passive { UNDER_PRESSURE } else { NOMINAL }));
            zones_read.push(format!(
                "{ZONE_PREFIX}{number}{kind}: {temperature} m°C, passive at {passive} m°C{}",
                if at_passive { ", reached" } else { "" }
            ));
        }
        if zones_read.is_empty() {
            return not_read(
                &format!(
                    "no thermal zone under {} has a cooling device bound to a passive trip \
                     point",
                    root.join(ZONES).display()
                ),
                READ_WITH,
                Some(zones_read),
            );
        }
        // Zones with a passive point, none whose temperature reads: `level` is still `None`,
        // a reading that failed, and nothing is said not read.
        Pressure {
            level,
            unread: None,
            read_with: READ_WITH,
            zones: Some(zones_read),
        }
    }

    /// The zones listed in `folder`, by their number, in the order of their numbers.
    fn zones(folder: &Path) -> Vec<(u64, PathBuf)> {
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut zones: Vec<(u64, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let number = numbered(entry.file_name().to_str()?, ZONE_PREFIX, "")?;
                Some((number, entry.path()))
            })
            .collect();
        zones.sort_unstable_by_key(|(number, _)| *number);
        zones
    }

    /// The lowest temperature of the passive trip points of `zone`, bound or not, when a
    /// cooling device is bound to one of them at least ([`bound_points`]): the zone is then
    /// one the system cools, and its lowest passive point is where it starts to (the regulator
    /// of power of Linux, on ARM, starts to lower the power at a first passive point no device
    /// is bound to, and binds its devices to the second). `None` when no passive point of the
    /// zone has a device bound to it, or none reads.
    fn lowest_passive_point(zone: &Path) -> Option<i64> {
        let entries = fs::read_dir(zone).ok()?;
        let passive: Vec<u64> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let number = numbered(entry.file_name().to_str()?, TRIP_PREFIX, TRIP_KIND_SUFFIX)?;
                let kind = fs::read_to_string(entry.path()).ok()?;
                (kind.trim() == PASSIVE).then_some(number)
            })
            .collect();
        let bound = bound_points(zone);
        if !passive.iter().any(|number| bound.contains(number)) {
            return None;
        }
        passive
            .iter()
            .filter_map(|number| {
                temperature(&zone.join(format!("{TRIP_PREFIX}{number}{TRIP_TEMPERATURE_SUFFIX}")))
            })
            .min()
    }

    /// The trip points of `zone` a cooling device is bound to, each once: what its files
    /// `cdev<m>_trip_point` hold, but `-1` (bound to none) and what does not read.
    fn bound_points(zone: &Path) -> BTreeSet<u64> {
        let Ok(entries) = fs::read_dir(zone) else {
            return BTreeSet::new();
        };
        entries
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| numbered(name, BINDING_PREFIX, BINDING_SUFFIX).is_some())
            })
            .filter_map(|entry| number_in(&entry.path()))
            .collect()
    }

    /// The number of a name written `<prefix><number><suffix>`, the number in digits only
    /// (no sign: the parse alone would take `+1`; an empty number does not parse).
    fn numbered(name: &str, prefix: &str, suffix: &str) -> Option<u64> {
        let digits = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    }

    /// A temperature in `file`, in thousandths of a degree Celsius; `None` when it does not
    /// read, or lies under absolute zero.
    fn temperature(file: &Path) -> Option<i64> {
        number_in(file).filter(|&value| value >= ABSOLUTE_ZERO)
    }

    /// The number written in `file`, blanks around it left aside; `None` when it does not
    /// read as one of `T`.
    fn number_in<T: std::str::FromStr>(file: &Path) -> Option<T> {
        fs::read_to_string(file).ok()?.trim().parse().ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A folder of devices made by hand under the system's temporary folder, for one
        /// test: each file of `files` written in it, its path relative to it.
        fn devices(test: &str, files: &[(&str, &str)]) -> crate::test_support::TestFolder {
            crate::test_support::TestFolder::with(&format!("thermal-{test}"), files)
        }

        /// Reads the pressure under a folder of devices made of `files`, then removes it.
        fn read(test: &str, files: &[(&str, &str)]) -> Pressure {
            // The folder removed when it goes, after the read.
            pressure_under(&devices(test, files))
        }

        /// Whether `pressure` is said not read, with the system, for want of a zone the system cools.
        fn said_not_read(pressure: &Pressure) -> bool {
            pressure.level.is_none()
                && pressure.unread.as_ref().is_some_and(|why| {
                    why.starts_with(&format!("not read on {}: ", std::env::consts::OS))
                        && why.contains("no thermal zone under")
                })
        }

        /// Two zones the system cools, under their passive points: nominal. Each compared to the
        /// lowest of its passive points, the other kinds of points left aside.
        #[test]
        fn zones_under_their_passive_point_are_nominal() {
            let pressure = read(
                "nominal",
                &[
                    ("class/thermal/thermal_zone0/temp", "45000\n"),
                    ("class/thermal/thermal_zone0/type", "cpu-thermal\n"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive\n"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "75000\n"),
                    ("class/thermal/thermal_zone0/cdev0_trip_point", "0\n"),
                    // A lower point of another kind does not count, bound or not.
                    ("class/thermal/thermal_zone0/trip_point_1_type", "active\n"),
                    ("class/thermal/thermal_zone0/trip_point_1_temp", "40000\n"),
                    ("class/thermal/thermal_zone0/cdev1_trip_point", "1\n"),
                    ("class/thermal/thermal_zone1/temp", "60000"),
                    ("class/thermal/thermal_zone1/type", "acpitz"),
                    ("class/thermal/thermal_zone1/trip_point_0_type", "critical"),
                    ("class/thermal/thermal_zone1/trip_point_0_temp", "105000"),
                    ("class/thermal/thermal_zone1/trip_point_1_type", "passive"),
                    ("class/thermal/thermal_zone1/trip_point_1_temp", "85000"),
                    ("class/thermal/thermal_zone1/cdev3_trip_point", "1"),
                ],
            );
            assert_eq!(pressure.level, Some(NOMINAL));
            assert_eq!(pressure.unread, None);
            assert_eq!(
                pressure.zones,
                Some(vec![
                    "thermal_zone0 (cpu-thermal): 45000 m°C, passive at 75000 m°C".to_owned(),
                    "thermal_zone1 (acpitz): 60000 m°C, passive at 85000 m°C".to_owned(),
                ])
            );
        }

        /// One zone at the lowest of its passive points puts the machine under
        /// pressure: the point itself counts as reached. A device bound to a passive point
        /// makes the zone count, whatever the mode of its files (the zones of the hardware
        /// tree give points that can be written).
        #[test]
        fn a_zone_at_its_lowest_passive_point_puts_the_machine_under_pressure() {
            let pressure = read(
                "pressure",
                &[
                    ("class/thermal/thermal_zone0/temp", "50000"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "90000"),
                    ("class/thermal/thermal_zone0/cdev0_trip_point", "0"),
                    ("class/thermal/thermal_zone2/temp", "70000"),
                    ("class/thermal/thermal_zone2/type", "cpu-thermal"),
                    ("class/thermal/thermal_zone2/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone2/trip_point_0_temp", "95000"),
                    ("class/thermal/thermal_zone2/trip_point_3_type", "passive"),
                    ("class/thermal/thermal_zone2/trip_point_3_temp", "70000"),
                    ("class/thermal/thermal_zone2/cdev0_trip_point", "0"),
                    ("class/thermal/thermal_zone2/cdev1_trip_point", "3"),
                ],
            );
            assert_eq!(pressure.level, Some(UNDER_PRESSURE));
            assert!(
                pressure
                    .zones
                    .as_ref()
                    .is_some_and(|zones| zones.len() == 2
                        && zones[1].ends_with("passive at 70000 m°C, reached")),
                "{pressure:?}"
            );
        }

        /// The zones whose passive points no cooling device is bound to are left aside,
        /// even when they are over them: a device bound to a point of another kind only, one
        /// bound to none (`-1`), no device at all.
        const UNBOUND_ZONES: [(&str, &str); 14] = [
            // A device bound to an active point only.
            ("class/thermal/thermal_zone0/temp", "60000"),
            ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
            ("class/thermal/thermal_zone0/trip_point_0_temp", "50000"),
            ("class/thermal/thermal_zone0/trip_point_1_type", "active"),
            ("class/thermal/thermal_zone0/trip_point_1_temp", "40000"),
            ("class/thermal/thermal_zone0/cdev0_trip_point", "1"),
            // A device bound to none.
            ("class/thermal/thermal_zone1/temp", "60000"),
            ("class/thermal/thermal_zone1/trip_point_0_type", "passive"),
            ("class/thermal/thermal_zone1/trip_point_0_temp", "50000"),
            ("class/thermal/thermal_zone1/cdev0_trip_point", "-1"),
            // No device at all.
            ("class/thermal/thermal_zone2/temp", "60000"),
            ("class/thermal/thermal_zone2/type", "iwlwifi_1"),
            ("class/thermal/thermal_zone2/trip_point_0_type", "passive"),
            ("class/thermal/thermal_zone2/trip_point_0_temp", "50000"),
        ];

        /// A zone none of whose passive points has a cooling device bound to it does not
        /// count, even when it is over them: beside a zone that binds one, only that zone is
        /// compared; alone, the pressure is not read.
        #[test]
        fn a_zone_no_device_is_bound_to_does_not_count() {
            let mut files = UNBOUND_ZONES.to_vec();
            files.extend([
                ("class/thermal/thermal_zone3/temp", "40000"),
                ("class/thermal/thermal_zone3/trip_point_0_type", "passive"),
                ("class/thermal/thermal_zone3/trip_point_0_temp", "80000"),
                ("class/thermal/thermal_zone3/cdev0_trip_point", "0"),
            ]);
            let pressure = read("unbound", &files);
            assert_eq!(pressure.level, Some(NOMINAL), "{pressure:?}");
            assert_eq!(
                pressure.zones,
                Some(vec![
                    "thermal_zone3: 40000 m°C, passive at 80000 m°C".to_owned()
                ])
            );
            let alone = read("unbound-alone", &UNBOUND_ZONES);
            assert!(said_not_read(&alone), "{alone:?}");
        }

        /// The zone of the regulator of power of Linux on ARM: its first passive point, which
        /// starts the regulator, has no device bound to it; the next has. The zone counts,
        /// compared to its first point.
        #[test]
        fn the_zone_of_the_power_regulator_is_compared_to_its_first_passive_point() {
            let pressure = read(
                "regulator",
                &[
                    ("class/thermal/thermal_zone0/temp", "80000"),
                    ("class/thermal/thermal_zone0/type", "cpu_thermal"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "68000"),
                    ("class/thermal/thermal_zone0/trip_point_1_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_1_temp", "85000"),
                    ("class/thermal/thermal_zone0/cdev0_trip_point", "1"),
                    ("class/thermal/thermal_zone0/cdev1_trip_point", "1"),
                ],
            );
            assert_eq!(pressure.level, Some(UNDER_PRESSURE), "{pressure:?}");
            assert_eq!(
                pressure.zones,
                Some(vec![
                    "thermal_zone0 (cpu_thermal): 80000 m°C, passive at 68000 m°C, reached"
                        .to_owned()
                ])
            );
        }

        /// The package zone of Intel: passive thresholds of alert, here at 0, no cooling
        /// device bound to them. Over them, the machine is still not under pressure:
        /// with no other zone, the pressure is not read.
        #[test]
        fn the_package_zone_of_intel_at_zero_is_not_read() {
            let pressure = read(
                "package",
                &[
                    ("class/thermal/thermal_zone0/temp", "50000"),
                    ("class/thermal/thermal_zone0/type", "x86_pkg_temp"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "0"),
                    ("class/thermal/thermal_zone0/trip_point_1_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_1_temp", "0"),
                ],
            );
            assert!(said_not_read(&pressure), "{pressure:?}");
        }

        /// No zone the system cools: the pressure is not read, and says so with
        /// the system.
        #[test]
        fn without_a_passive_point_the_pressure_is_not_read() {
            let without = read(
                "without",
                &[
                    // No passive point.
                    ("class/thermal/thermal_zone1/temp", "50000"),
                    ("class/thermal/thermal_zone1/trip_point_0_type", "critical"),
                    ("class/thermal/thermal_zone1/trip_point_0_temp", "100000"),
                    ("class/thermal/thermal_zone1/cdev0_trip_point", "0"),
                    // A point Linux leaves unset.
                    ("class/thermal/thermal_zone3/temp", "50000"),
                    ("class/thermal/thermal_zone3/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone3/trip_point_0_temp", "-274000"),
                    ("class/thermal/thermal_zone3/cdev0_trip_point", "0"),
                    // Not a zone.
                    ("class/thermal/cooling_device0/type", "Processor"),
                    ("class/thermal/thermal_zonex/temp", "99000"),
                ],
            );
            let nothing = read("nothing", &[]);
            assert!(said_not_read(&without), "{without:?}");
            assert!(said_not_read(&nothing), "{nothing:?}");
        }

        /// Zones the system cools, none of whose temperatures reads: a reading
        /// that failed, not a system that gives none. No level and nothing said not read:
        /// the machine is not at rest.
        #[test]
        fn a_temperature_that_does_not_read_is_a_failed_reading() {
            let pressure = read(
                "failed",
                &[
                    // No temperature.
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "90000"),
                    ("class/thermal/thermal_zone0/cdev0_trip_point", "0"),
                    // A temperature that is not one.
                    ("class/thermal/thermal_zone2/temp", "hot"),
                    ("class/thermal/thermal_zone2/type", "cpu-thermal"),
                    ("class/thermal/thermal_zone2/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone2/trip_point_0_temp", "85000"),
                    ("class/thermal/thermal_zone2/cdev0_trip_point", "0"),
                ],
            );
            assert_eq!(pressure.level, None);
            assert_eq!(pressure.unread, None);
            assert_eq!(
                pressure.zones,
                Some(vec![
                    "thermal_zone0: temperature not read, passive at 90000 m°C".to_owned(),
                    "thermal_zone2 (cpu-thermal): temperature not read, passive at 85000 m°C"
                        .to_owned(),
                ])
            );
        }

        #[test]
        fn a_number_is_read_from_its_name() {
            assert_eq!(numbered("thermal_zone12", ZONE_PREFIX, ""), Some(12));
            assert_eq!(
                numbered("trip_point_3_type", TRIP_PREFIX, TRIP_KIND_SUFFIX),
                Some(3)
            );
            assert_eq!(
                numbered("cdev10_trip_point", BINDING_PREFIX, BINDING_SUFFIX),
                Some(10)
            );
            assert_eq!(
                numbered("cdev0_weight", BINDING_PREFIX, BINDING_SUFFIX),
                None
            );
            for refused in ["thermal_zone", "thermal_zone-1", "thermal_zonex", "zone1"] {
                assert_eq!(numbered(refused, ZONE_PREFIX, ""), None, "{refused}");
            }
            assert_eq!(
                numbered("trip_point_3_temp", TRIP_PREFIX, TRIP_KIND_SUFFIX),
                None
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On this machine, the pressure is read, or said not read with its system; never both.
    #[test]
    fn the_pressure_of_this_machine_is_read_or_said_not_read() {
        let pressure = start().finish();
        assert!(!pressure.read_with.is_empty());
        assert!(
            pressure.level.is_none() || pressure.unread.is_none(),
            "{pressure:?}"
        );
        if let Some(why) = &pressure.unread {
            assert!(why.contains(std::env::consts::OS), "{why}");
        }
    }
}
