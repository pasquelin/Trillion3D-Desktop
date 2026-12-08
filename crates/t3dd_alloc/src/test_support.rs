//! What the tests of this crate share, and nothing the crate ships
//! (docs/regles/07-conventions-rust.md, the section on the test aids): the values of the memory
//! settings of a desktop of this system, and, on the Apple systems, the pressure the key and the
//! signal give now.

use crate::budget::DeviceClass;
use crate::settings::{MemoryRuleFacts, MemorySettingsValues};

/// The defaults of the memory settings of a desktop of this system whose pages are
/// `page_bytes` and whose allowed memory is `allowed_bytes`.
pub fn desktop_values(page_bytes: u32, allowed_bytes: u64) -> MemorySettingsValues {
    MemorySettingsValues::with_rules(&MemoryRuleFacts {
        page_bytes,
        allowed_bytes,
        device_class: DeviceClass::Desktop,
        os: std::env::consts::OS,
    })
}

/// On the Apple systems, the reading of the kernel's pressure key now, with the thresholds and
/// the conversion of the probe: what the tests compare the signal's level with.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub fn kernel_pressure_now() -> crate::PressureReading {
    crate::machine::key_reading_now()
}

/// On the Apple systems, the level the system's memory pressure signal holds now, in the
/// engine's words; `None` when nothing was posted.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub fn signal_pressure_now() -> Option<crate::MemoryPressure> {
    crate::machine::signal_level_now()
}
