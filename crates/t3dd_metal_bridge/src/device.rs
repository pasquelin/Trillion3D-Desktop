//! The identity of a device of the boundary (invariant 7 of `docs/design/gpu.md` §10).
//!
//! Every opening of a device, reopening included, takes a new [`DeviceId`] from one counter of
//! the process, never reused. Everything the boundary gives back carries it, and every call
//! that receives such a value compares it first: a value of device A given to device B is
//! refused (`gpu.wrong_device`), never acted on.
//!
//! A slot carries only the low 32 bits of the identity, its [`DeviceTag`]; for that tag to stay
//! unique, the boundary refuses to open a device past 2³² openings in one process (P3 of the
//! audit).
//!
//! The opening of the device itself (the adapter, its queues, its capabilities) comes with the
//! native objects.

use core::sync::atomic::{AtomicU64, Ordering};

use crate::BridgeError;

/// Fixed (format): the identity the first device of the process takes; with [`LAST_DEVICE_ID`],
/// the identities are exactly the 2³² values a tag can hold.
const FIRST_DEVICE_ID: u64 = 0;

/// The highest identity a device may take: past it, two devices would share a tag.
const LAST_DEVICE_ID: u64 = u32::MAX as u64;

/// The next identity to give. Its only use is uniqueness: every change is one read-modify-write
/// of this one atomic, and the modifications of one atomic are totally ordered whatever the
/// ordering asked, so `Relaxed` is enough.
static NEXT_DEVICE_ID: AtomicU64 = AtomicU64::new(FIRST_DEVICE_ID);

/// The identity of one opening of a device, unique in the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceId(u64);

/// The low 32 bits of a [`DeviceId`], carried by every slot of the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceTag(u32);

impl DeviceId {
    /// A new identity, never given before in this process; refused once the process opened as
    /// many devices as a tag can tell apart (`gpu.device_opens_exhausted`).
    pub fn new() -> Result<Self, BridgeError> {
        NEXT_DEVICE_ID
            .try_update(Ordering::Relaxed, Ordering::Relaxed, identity_after)
            .map(Self)
            .map_err(|_| BridgeError::DeviceOpensExhausted)
    }

    /// The identity as a number, for reports.
    pub fn value(self) -> u64 {
        self.0
    }

    /// The tag of the identity: its low 32 bits, unique while no identity passes
    /// [`LAST_DEVICE_ID`].
    #[inline]
    pub fn tag(self) -> DeviceTag {
        // The identities stop at `LAST_DEVICE_ID`, `u32::MAX`: the cast keeps every bit.
        DeviceTag(self.0 as u32)
    }
}

/// The identity that follows `given`, or `None` once `given` is the last one.
fn identity_after(given: u64) -> Option<u64> {
    (given <= LAST_DEVICE_ID).then_some(given + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_are_never_given_twice() {
        let first = DeviceId::new();
        let second = DeviceId::new();
        assert!(matches!((first, second), (Ok(a), Ok(b)) if a != b && a.tag() != b.tag()));
    }

    #[test]
    fn openings_stop_before_two_devices_share_a_tag() {
        assert_eq!(identity_after(LAST_DEVICE_ID - 1), Some(LAST_DEVICE_ID));
        // The last identity is given, then nothing more.
        assert_eq!(identity_after(LAST_DEVICE_ID), Some(LAST_DEVICE_ID + 1));
        assert_eq!(identity_after(LAST_DEVICE_ID + 1), None);
    }
}
