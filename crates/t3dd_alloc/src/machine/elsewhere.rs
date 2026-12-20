//! A system with no reading written yet (WebAssembly in a browser, until its own chantier;
//! any other): every fact takes its most cautious value, or is absent (the cache line; the
//! physical memory, for which the rules read `memory.unread_total_bytes`), and says why.

use super::{FactOrigin, ProbeReading};
use crate::pressure::{PressureReading, PressureThresholds};

/// The reason every fact gives here.
const NOT_READ_HERE: &str = "no reading is written for this system";

pub(super) fn read_page_bytes() -> Result<u32, &'static str> {
    Err(NOT_READ_HERE)
}

pub(super) fn read_cache_line_bytes() -> Result<u32, &'static str> {
    Err(NOT_READ_HERE)
}

/// The physical memory has no reading here.
pub(super) const READS_TOTAL: bool = false;

pub(super) fn read_total_bytes() -> Result<u64, &'static str> {
    Err(NOT_READ_HERE)
}

pub(super) fn read_allowed_bytes(total_bytes: u64) -> (u64, FactOrigin) {
    (
        total_bytes,
        FactOrigin::NoReading {
            reason: NOT_READ_HERE,
        },
    )
}

/// Reads nothing: the pressure stays normal, marked unreadable.
pub(crate) struct PressureProbe;

impl PressureProbe {
    pub(crate) fn new() -> Self {
        Self
    }

    /// Normal and unreadable; the allowed memory, the fallback and its reason.
    pub(super) fn read_system(
        &mut self,
        _thresholds: &PressureThresholds,
        total_bytes: u64,
    ) -> ProbeReading {
        let (allowed_bytes, allowed_origin) = read_allowed_bytes(total_bytes);
        ProbeReading {
            pressure: PressureReading::unreadable(NOT_READ_HERE),
            allowed_bytes,
            allowed_origin,
        }
    }
}
