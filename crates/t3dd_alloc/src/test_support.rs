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

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use crate::machine::{kernel_pressure_now, signal_pressure_now};
