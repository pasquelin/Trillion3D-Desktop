//! The thermal pressure of the machine: whether its heat holds it back. Read where the system
//! gives it, never supposed (DEC-148):
//!
//! - macOS: the level the system publishes (`com.apple.system.thermalpressurelevel`, read by
//!   `notifyutil`), 0 nominal to 4. A reading that fails gives no level, and the machine is
//!   not at rest, as it always was there;
//! - Linux: each thermal zone of `/sys/class/thermal`, its temperature against the lowest of
//!   its `passive` trip points, where the system starts to slow the machine down to cool it.
//!   A zone at or over it puts the machine under pressure (level 1); none, nominal (0). A
//!   machine with no zone that gives both is not read;
//! - Windows and every other system: not read.
//!
//! A pressure not read never makes a machine "not at rest": the result says it was not read,
//! and on which system, and the run goes on.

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
    /// On Linux, each zone compared: its name, its kind, its temperature and its passive
    /// point.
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

    use super::Pressure;
    use std::process::{Child, Command};

    /// The program that reads it.
    const PROGRAM: &str = "notifyutil";
    /// The name of the level, among the notifications of the system.
    const LEVEL_NAME: &str = "com.apple.system.thermalpressurelevel";
    /// How it is read here.
    const READ_WITH: &str = "notifyutil -g com.apple.system.thermalpressurelevel";

    pub(super) type Started = Result<Child, String>;

    pub(super) fn start() -> Started {
        crate::start(PROGRAM, Command::new(PROGRAM).args(["-g", LEVEL_NAME]))
    }

    /// The level: the last word of what the program prints (`<name> <level>`); none when it
    /// fails or prints something else.
    pub(super) fn finish(started: Started) -> Pressure {
        Pressure {
            level: crate::collect(PROGRAM, started).ok().and_then(|text| {
                text.split_whitespace()
                    .last()
                    .and_then(|level| level.parse::<u64>().ok())
            }),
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

    /// Where Linux mounts its folder of devices.
    const DEVICES_ROOT: &str = "/sys";

    pub(super) type Started = Pressure;

    pub(super) fn start() -> Started {
        super::sysfs::pressure_under(Path::new(DEVICES_ROOT))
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
/// `class/thermal/thermal_zone<n>` that gives its temperature (`temp`) and at least one trip
/// point of the kind `passive` (`trip_point_<k>_type`, its temperature in
/// `trip_point_<k>_temp`), both in thousandths of a degree Celsius, compared to the lowest of
/// those points. A zone that does not give both is passed over; none compared, the pressure
/// is not read.
///
/// Built for the tests on every system: they read a folder of devices made by hand.
#[cfg(any(target_os = "linux", target_os = "android", test))]
mod sysfs {
    use super::{Pressure, not_read};
    use std::fs;
    use std::path::Path;

    /// The level of a machine whose zones are all under their passive points: nominal.
    const NOMINAL: u64 = 0;

    /// The level a thermal zone at its passive point gives: the first level over
    /// [`NOMINAL`] on the scale of the setting (`T3DD_BENCH_THERMAL_PRESSURE_LIMIT`, the
    /// scale of macOS, 0 to 4), the system slowing the machine down to cool it.
    const UNDER_PRESSURE: u64 = 1;

    /// Where the thermal zones are listed, under the folder of devices.
    const ZONES: &str = "class/thermal";
    /// The name of a zone, before its number.
    const ZONE_PREFIX: &str = "thermal_zone";
    /// The temperature of a zone.
    const TEMPERATURE: &str = "temp";
    /// The kind of a zone (`x86_pkg_temp`, `cpu-thermal`…), written beside its reading.
    const KIND: &str = "type";
    /// The name of a trip point of a zone, before its number.
    const TRIP_PREFIX: &str = "trip_point_";
    /// The file of a trip point that holds its kind, after its number.
    const TRIP_KIND_SUFFIX: &str = "_type";
    /// The file of a trip point that holds its temperature, after its number.
    const TRIP_TEMPERATURE_SUFFIX: &str = "_temp";
    /// The kind of trip point at which the system slows the machine down to cool it.
    const PASSIVE: &str = "passive";
    /// Absolute zero, in thousandths of a degree Celsius: Linux writes a temperature it does
    /// not have under it (`-274000`), never a reading.
    const ABSOLUTE_ZERO: i64 = -273_150;
    /// How the pressure is read here.
    const READ_WITH: &str = "/sys/class/thermal/thermal_zone<n>: temp against the lowest \
                             passive trip point (trip_point_<k>_type, trip_point_<k>_temp)";

    /// The pressure read under `root`, the folder of devices.
    pub(super) fn pressure_under(root: &Path) -> Pressure {
        let mut compared = Vec::new();
        let mut under_pressure = false;
        for (number, zone) in zones(&root.join(ZONES)) {
            let Some(temperature) = temperature(&zone.join(TEMPERATURE)) else {
                continue;
            };
            let Some(passive) = lowest_passive_point(&zone) else {
                continue;
            };
            let kind = fs::read_to_string(zone.join(KIND)).unwrap_or_default();
            let kind = match kind.trim() {
                "" => String::new(),
                named => format!(" ({named})"),
            };
            let at_passive = temperature >= passive;
            under_pressure |= at_passive;
            compared.push(format!(
                "{ZONE_PREFIX}{number}{kind}: {temperature} m°C, passive at {passive} m°C{}",
                if at_passive { ", reached" } else { "" }
            ));
        }
        if compared.is_empty() {
            return not_read(
                &format!(
                    "no thermal zone under {} gives a temperature and a passive trip point",
                    root.join(ZONES).display()
                ),
                READ_WITH,
                Some(compared),
            );
        }
        Pressure {
            level: Some(if under_pressure {
                UNDER_PRESSURE
            } else {
                NOMINAL
            }),
            unread: None,
            read_with: READ_WITH,
            zones: Some(compared),
        }
    }

    /// The zones listed in `folder`, by their number, in the order of their numbers.
    fn zones(folder: &Path) -> Vec<(u64, std::path::PathBuf)> {
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut zones: Vec<(u64, std::path::PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let number = numbered(entry.file_name().to_str()?, ZONE_PREFIX, "")?;
                Some((number, entry.path()))
            })
            .collect();
        zones.sort_unstable_by_key(|(number, _)| *number);
        zones
    }

    /// The lowest temperature of the passive trip points of `zone`; `None` when it has none
    /// that reads.
    fn lowest_passive_point(zone: &Path) -> Option<i64> {
        fs::read_dir(zone)
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let number = numbered(entry.file_name().to_str()?, TRIP_PREFIX, TRIP_KIND_SUFFIX)?;
                let kind = fs::read_to_string(entry.path()).ok()?;
                if kind.trim() != PASSIVE {
                    return None;
                }
                temperature(&zone.join(format!("{TRIP_PREFIX}{number}{TRIP_TEMPERATURE_SUFFIX}")))
            })
            .min()
    }

    /// The number of a name written `<prefix><number><suffix>`, the number in digits only.
    fn numbered(name: &str, prefix: &str, suffix: &str) -> Option<u64> {
        let digits = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    }

    /// A temperature in `file`, in thousandths of a degree Celsius; `None` when it does not
    /// read, or lies under absolute zero.
    fn temperature(file: &Path) -> Option<i64> {
        fs::read_to_string(file)
            .ok()?
            .trim()
            .parse()
            .ok()
            .filter(|&value| value >= ABSOLUTE_ZERO)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A folder of devices made by hand under the system's temporary folder, for one
        /// test: each file of `files` written in it, its path relative to it.
        fn devices(test: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
            let root = std::env::temp_dir().join(format!(
                "bench-runner-thermal-{}-{test}",
                std::process::id()
            ));
            let _absent = fs::remove_dir_all(&root);
            let made = fs::create_dir_all(&root);
            assert!(made.is_ok(), "{made:?}");
            for (path, text) in files {
                let file = root.join(path);
                let written = file
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| fs::write(&file, text));
                assert!(written.is_ok(), "{written:?}");
            }
            root
        }

        /// Reads the pressure under a folder of devices made of `files`, then removes it.
        fn read(test: &str, files: &[(&str, &str)]) -> Pressure {
            let root = devices(test, files);
            let pressure = pressure_under(&root);
            let _cleaned = fs::remove_dir_all(&root);
            pressure
        }

        /// Two zones under their passive points: nominal. Each zone compared to the lowest
        /// of its passive points, the other kinds of points left aside.
        #[test]
        fn zones_under_their_passive_point_are_nominal() {
            let pressure = read(
                "nominal",
                &[
                    ("class/thermal/thermal_zone0/temp", "45000\n"),
                    ("class/thermal/thermal_zone0/type", "x86_pkg_temp\n"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive\n"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "95000\n"),
                    // A lower point of another kind does not count.
                    ("class/thermal/thermal_zone0/trip_point_1_type", "active\n"),
                    ("class/thermal/thermal_zone0/trip_point_1_temp", "40000\n"),
                    ("class/thermal/thermal_zone1/temp", "60000"),
                    ("class/thermal/thermal_zone1/trip_point_0_type", "critical"),
                    ("class/thermal/thermal_zone1/trip_point_0_temp", "105000"),
                    ("class/thermal/thermal_zone1/trip_point_1_type", "passive"),
                    ("class/thermal/thermal_zone1/trip_point_1_temp", "85000"),
                ],
            );
            assert_eq!(pressure.level, Some(NOMINAL));
            assert_eq!(pressure.unread, None);
            assert_eq!(
                pressure.zones,
                Some(vec![
                    "thermal_zone0 (x86_pkg_temp): 45000 m°C, passive at 95000 m°C".to_owned(),
                    "thermal_zone1: 60000 m°C, passive at 85000 m°C".to_owned(),
                ])
            );
        }

        /// One zone at the lowest of its passive points puts the machine under pressure:
        /// the point itself counts as reached.
        #[test]
        fn a_zone_at_its_lowest_passive_point_puts_the_machine_under_pressure() {
            let pressure = read(
                "pressure",
                &[
                    ("class/thermal/thermal_zone0/temp", "50000"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "90000"),
                    ("class/thermal/thermal_zone2/temp", "70000"),
                    ("class/thermal/thermal_zone2/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone2/trip_point_0_temp", "95000"),
                    ("class/thermal/thermal_zone2/trip_point_3_type", "passive"),
                    ("class/thermal/thermal_zone2/trip_point_3_temp", "70000"),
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

        /// A zone without a temperature, without a passive point, or whose values do not
        /// read is passed over; with none left, the pressure is not read, and says so with
        /// the system.
        #[test]
        fn without_a_readable_zone_the_pressure_is_not_read() {
            let unreadable = read(
                "unreadable",
                &[
                    // No temperature.
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "90000"),
                    // No passive point.
                    ("class/thermal/thermal_zone1/temp", "50000"),
                    ("class/thermal/thermal_zone1/trip_point_0_type", "critical"),
                    ("class/thermal/thermal_zone1/trip_point_0_temp", "100000"),
                    // A temperature that is not one, and a point Linux leaves unset.
                    ("class/thermal/thermal_zone2/temp", "hot"),
                    ("class/thermal/thermal_zone2/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone2/trip_point_0_temp", "90000"),
                    ("class/thermal/thermal_zone3/temp", "50000"),
                    ("class/thermal/thermal_zone3/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone3/trip_point_0_temp", "-274000"),
                    // Not a zone.
                    ("class/thermal/cooling_device0/type", "Processor"),
                    ("class/thermal/thermal_zonex/temp", "99000"),
                ],
            );
            let nothing = read("nothing", &[]);
            for pressure in [&unreadable, &nothing] {
                assert_eq!(pressure.level, None);
                assert!(
                    pressure.unread.as_ref().is_some_and(|why| why
                        .starts_with(&format!("not read on {}: ", std::env::consts::OS))
                        && why.contains("no thermal zone under")),
                    "{pressure:?}"
                );
            }
        }

        #[test]
        fn a_number_is_read_from_its_name() {
            assert_eq!(numbered("thermal_zone12", ZONE_PREFIX, ""), Some(12));
            assert_eq!(
                numbered("trip_point_3_type", TRIP_PREFIX, TRIP_KIND_SUFFIX),
                Some(3)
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
