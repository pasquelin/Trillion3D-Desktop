//! The memory of the card, as Metal says it (F25, `docs/design/gpu.md` amendment 10 line 211,
//! amendment 26 line 3): the budget the system recommends to the device, and what the device holds
//! now. Two safe messages of the binding, read at the service point, never in an image.

use objc2_metal::MTLDevice;

use crate::device::BridgeDevice;

/// The memory of the card a device reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryBudget {
    /// The memory the system recommends the device keeps its working set within
    /// (`recommendedMaxWorkingSetSize`).
    pub budget_bytes: u64,
    /// The size of every resource the device allocated, now (`currentAllocatedSize`).
    pub used_bytes: u64,
}

impl BridgeDevice {
    /// The budget of the device and what it holds now (F25): two messages, without an allocation
    /// nor a wait.
    pub fn memory_budget(&self) -> MemoryBudget {
        let native = self.native();
        MemoryBudget {
            budget_bytes: native.recommendedMaxWorkingSetSize(),
            used_bytes: u64::try_from(native.currentAllocatedSize()).unwrap_or(u64::MAX),
        }
    }
}
