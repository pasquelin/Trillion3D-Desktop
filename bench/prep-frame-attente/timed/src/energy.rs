//! B8, the energy per frame (spec 380, the choice of the maintainer of 2026-12-21;
//! `002-boucle-d-image` A22.7): the energy the system counts for this process, read without
//! administrator rights before and after each run of waits, and divided by its waits, one wait
//! being one frame. On the Apple systems, through the boundary crate of the engine
//! (`t3dd_apple_process_energy`); elsewhere, not measured here (DEC-148).

/// The energy this process has used since it began, in nanojoules; none when it is not read.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub fn process_nj() -> Option<u64> {
    t3dd_apple_process_energy::process_energy_nj()
}

/// Why the energy is not published, when a reading failed.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub const NOT_MEASURED: &str =
    "not measured: the system refused the version 6 of the resource usage of the process";

/// Not read on this system.
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
)))]
pub fn process_nj() -> Option<u64> {
    None
}

/// Why the energy is not published on this system.
#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
)))]
pub const NOT_MEASURED: &str = "not measured here: the energy of the process is read on the Apple systems only, without administrator rights (DEC-148)";

/// `total` with the energy between `before` and `after` added; none as soon as one reading is
/// missing, so that a series never publishes the energy of only some of its waits.
pub fn added(total: Option<u64>, before: Option<u64>, after: Option<u64>) -> Option<u64> {
    Some(total?.saturating_add(after?.saturating_sub(before?)))
}

/// The energy per frame of `waits` waits that used `total` nanojoules; none when the energy was
/// not read or no wait ran.
pub fn per_frame(total: Option<u64>, waits: usize) -> Option<f64> {
    (waits > 0).then_some(())?;
    Some(total? as f64 / waits as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The energy of a series adds every run of its waits; one reading missing leaves the series
    /// with none.
    #[test]
    fn the_energy_of_a_series_adds_its_runs() {
        let total = added(Some(0), Some(100), Some(250));
        assert_eq!(total, Some(150));
        assert_eq!(added(total, Some(1_000), Some(1_050)), Some(200));
        assert_eq!(added(total, None, Some(1_050)), None);
        assert_eq!(added(total, Some(1_000), None), None);
        assert_eq!(added(None, Some(1_000), Some(1_050)), None);
    }

    /// The energy per frame is the energy of the series over its waits; none without waits or
    /// without energy.
    #[test]
    fn the_energy_per_frame_divides_by_the_waits() {
        assert_eq!(per_frame(Some(1_000), 4), Some(250.0));
        assert_eq!(per_frame(Some(1_000), 0), None);
        assert_eq!(per_frame(None, 4), None);
    }

    /// On the Apple systems the process reads its energy, and it does not go down.
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos"
    ))]
    #[test]
    fn the_process_reads_its_energy() {
        let before = process_nj();
        let after = process_nj();
        assert!(before.is_some(), "{NOT_MEASURED}");
        assert!(after >= before, "{before:?} then {after:?}");
    }
}
