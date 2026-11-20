//! The thermal pressure of the machine: whether its heat holds it back. Read where the system
//! gives it, never supposed (DEC-148):
//!
//! - macOS: the level the system publishes (`com.apple.system.thermalpressurelevel`, read by
//!   `notifyutil`), 0 nominal to 4. A reading that fails gives no level, and the machine is
//!   not at rest, as it always was there;
//! - Linux: each thermal zone of `/sys/class/thermal`, its temperature against the lowest of
//!   its `passive` trip points, where the system starts to slow the machine down to cool it.
//!   Only the points the system cools at count: read only, over 0 °C (the package zone of
//!   Intel gives thresholds of alert as passive points, which a program writes). A zone at
//!   or over its point puts the machine under pressure (level 1); none, nominal (0). A
//!   machine with no zone that has such a point is not read; one whose zones have such a
//!   point, but none whose temperature reads, failed its reading, and is not at rest;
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
/// `class/thermal/thermal_zone<n>` that has a trip point of the kind `passive`
/// (`trip_point_<k>_type`, its temperature in `trip_point_<k>_temp`) the system cools at, and
/// gives its temperature (`temp`), both in thousandths of a degree Celsius, compared to the
/// lowest of those points. No zone with such a point: the pressure is not read. Zones with
/// such a point, none of whose temperatures reads: the reading failed, and the machine is not
/// at rest, as when a reading fails on macOS.
///
/// Built for the tests on every system: they read a folder of devices made by hand.
#[cfg(any(target_os = "linux", target_os = "android", test))]
mod sysfs {
    use super::{Pressure, not_read};
    use std::fs;
    use std::path::{Path, PathBuf};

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
    /// Absolute zero, in thousandths of a degree Celsius: Linux writes a temperature it does
    /// not have under it (`-274000`), never a reading.
    const ABSOLUTE_ZERO: i64 = -273_150;
    /// 0 °C, in thousandths of a degree: a passive point at it or under it is not one the
    /// system cools at. The package zone of Intel processors (`x86_pkg_temp`) gives passive
    /// points that are thresholds of alert, set by `thermald`, and Linux 5.4 writes 0 for one
    /// not set: counted, the machine would always be under pressure.
    const FREEZING: i64 = 0;
    /// The bits of a mode that let someone write the file: a passive point that can be
    /// written is a threshold a program sets (those of `x86_pkg_temp`), not a point the
    /// system cools at, which Linux gives read only.
    #[cfg(unix)]
    const WRITE_BITS: u32 = 0o222;
    /// How the pressure is read here.
    const READ_WITH: &str = "/sys/class/thermal/thermal_zone<n>: temp against the lowest \
                             passive trip point, read only and over 0 °C \
                             (trip_point_<k>_type, trip_point_<k>_temp)";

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
                    "no thermal zone under {} has a passive trip point the system cools at",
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

    /// The lowest temperature of the passive trip points of `zone` the system cools at: read
    /// only ([`writable`]), over 0 °C ([`FREEZING`]); `None` when it has none that reads.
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
                let file = zone.join(format!("{TRIP_PREFIX}{number}{TRIP_TEMPERATURE_SUFFIX}"));
                if writable(&file) {
                    return None;
                }
                temperature(&file).filter(|&point| point > FREEZING)
            })
            .min()
    }

    /// Whether the mode of `file` lets someone write it ([`WRITE_BITS`]).
    #[cfg(unix)]
    fn writable(file: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt as _;
        fs::metadata(file).is_ok_and(|meta| meta.permissions().mode() & WRITE_BITS != 0)
    }

    /// Outside Unix, no mode is read: the folder of devices is Linux's, read on Linux only;
    /// the tests that read one made by hand elsewhere write no point that can be written.
    #[cfg(not(unix))]
    fn writable(_file: &Path) -> bool {
        false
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
        /// test: each file of `files` written in it, its path relative to it. The points are
        /// given read only, as Linux gives those it cools at: on Unix, each file of the
        /// temperature of a trip point loses the write bits of its mode, but those named in
        /// `writable`.
        fn devices(test: &str, files: &[(&str, &str)], writable: &[&str]) -> PathBuf {
            let root = crate::tests::scratch(&format!("thermal-{test}"));
            for (path, text) in files {
                let file = root.join(path);
                let written = file
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| fs::write(&file, text));
                assert!(written.is_ok(), "{written:?}");
                if path.ends_with(TRIP_TEMPERATURE_SUFFIX) && !writable.contains(path) {
                    read_only(&file);
                }
            }
            root
        }

        /// Takes the write bits off the mode of `file`.
        #[cfg(unix)]
        fn read_only(file: &Path) {
            use std::os::unix::fs::PermissionsExt as _;
            let set = fs::metadata(file).and_then(|meta| {
                let mut permissions = meta.permissions();
                permissions.set_mode(permissions.mode() & !WRITE_BITS);
                fs::set_permissions(file, permissions)
            });
            assert!(set.is_ok(), "{set:?}");
        }

        /// Outside Unix, no mode is read ([`writable`]): nothing to change.
        #[cfg(not(unix))]
        fn read_only(_file: &Path) {}

        /// Reads the pressure under a folder of devices made of `files`, then removes it.
        fn read(test: &str, files: &[(&str, &str)], writable: &[&str]) -> Pressure {
            let root = devices(test, files, writable);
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
                    ("class/thermal/thermal_zone0/type", "cpu-thermal\n"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive\n"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "75000\n"),
                    // A lower point of another kind does not count.
                    ("class/thermal/thermal_zone0/trip_point_1_type", "active\n"),
                    ("class/thermal/thermal_zone0/trip_point_1_temp", "40000\n"),
                    ("class/thermal/thermal_zone1/temp", "60000"),
                    ("class/thermal/thermal_zone1/type", "acpitz"),
                    ("class/thermal/thermal_zone1/trip_point_0_type", "critical"),
                    ("class/thermal/thermal_zone1/trip_point_0_temp", "105000"),
                    ("class/thermal/thermal_zone1/trip_point_1_type", "passive"),
                    ("class/thermal/thermal_zone1/trip_point_1_temp", "85000"),
                ],
                &[],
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
                &[],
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

        /// A passive point at 0 °C, which Linux 5.4 writes for a threshold of the package
        /// zone of Intel not set, or under it, is not one the system cools at: a zone over
        /// it is not under pressure, and a zone with no other point is passed over.
        #[test]
        fn a_passive_point_at_zero_does_not_count() {
            let pressure = read(
                "zero",
                &[
                    ("class/thermal/thermal_zone0/temp", "50000"),
                    ("class/thermal/thermal_zone0/type", "x86_pkg_temp"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "0"),
                    ("class/thermal/thermal_zone1/temp", "50000"),
                    ("class/thermal/thermal_zone1/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone1/trip_point_0_temp", "-5000"),
                    ("class/thermal/thermal_zone1/trip_point_1_type", "passive"),
                    ("class/thermal/thermal_zone1/trip_point_1_temp", "90000"),
                ],
                &[],
            );
            assert_eq!(pressure.level, Some(NOMINAL), "{pressure:?}");
            assert_eq!(
                pressure.zones,
                Some(vec![
                    "thermal_zone1: 50000 m°C, passive at 90000 m°C".to_owned()
                ])
            );
        }

        /// A passive point that can be written is a threshold a program sets (`thermald`,
        /// on the package zone of Intel), not a point the system cools at: not counted, even
        /// when the zone is over it.
        #[test]
        #[cfg(unix)]
        fn a_passive_point_that_can_be_written_does_not_count() {
            let threshold = "class/thermal/thermal_zone0/trip_point_0_temp";
            let pressure = read(
                "writable",
                &[
                    ("class/thermal/thermal_zone0/temp", "60000"),
                    ("class/thermal/thermal_zone0/type", "x86_pkg_temp"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    (threshold, "50000"),
                    ("class/thermal/thermal_zone1/temp", "60000"),
                    ("class/thermal/thermal_zone1/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone1/trip_point_0_temp", "80000"),
                ],
                &[threshold],
            );
            assert_eq!(pressure.level, Some(NOMINAL), "{pressure:?}");
            assert_eq!(pressure.zones.as_ref().map(Vec::len), Some(1));
            // With that point alone, the machine has no point the system cools at.
            let alone = read(
                "writable-alone",
                &[
                    ("class/thermal/thermal_zone0/temp", "60000"),
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    (threshold, "50000"),
                ],
                &[threshold],
            );
            assert_eq!(alone.level, None);
            assert!(alone.unread.is_some(), "{alone:?}");
        }

        /// No zone with a passive point the system cools at: the pressure is not read, and
        /// says so with the system.
        #[test]
        fn without_a_passive_point_the_pressure_is_not_read() {
            let without = read(
                "without",
                &[
                    // No passive point.
                    ("class/thermal/thermal_zone1/temp", "50000"),
                    ("class/thermal/thermal_zone1/trip_point_0_type", "critical"),
                    ("class/thermal/thermal_zone1/trip_point_0_temp", "100000"),
                    // A point Linux leaves unset.
                    ("class/thermal/thermal_zone3/temp", "50000"),
                    ("class/thermal/thermal_zone3/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone3/trip_point_0_temp", "-274000"),
                    // Not a zone.
                    ("class/thermal/cooling_device0/type", "Processor"),
                    ("class/thermal/thermal_zonex/temp", "99000"),
                ],
                &[],
            );
            let nothing = read("nothing", &[], &[]);
            for pressure in [&without, &nothing] {
                assert_eq!(pressure.level, None);
                assert!(
                    pressure.unread.as_ref().is_some_and(|why| why
                        .starts_with(&format!("not read on {}: ", std::env::consts::OS))
                        && why.contains("no thermal zone under")),
                    "{pressure:?}"
                );
            }
        }

        /// Zones with a passive point, none of whose temperatures reads: a reading that
        /// failed, not a system that gives none. No level and nothing said not read: the
        /// machine is not at rest.
        #[test]
        fn a_temperature_that_does_not_read_is_a_failed_reading() {
            let pressure = read(
                "failed",
                &[
                    // No temperature.
                    ("class/thermal/thermal_zone0/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone0/trip_point_0_temp", "90000"),
                    // A temperature that is not one.
                    ("class/thermal/thermal_zone2/temp", "hot"),
                    ("class/thermal/thermal_zone2/type", "cpu-thermal"),
                    ("class/thermal/thermal_zone2/trip_point_0_type", "passive"),
                    ("class/thermal/thermal_zone2/trip_point_0_temp", "85000"),
                ],
                &[],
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
