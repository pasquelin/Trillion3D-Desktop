//! An open device: one per GPU opened, never a singleton. Two devices live side by side, each
//! with its own realization and its own capabilities.

use core::any::Any;

use crate::backend::DeviceBackend;
use crate::model::capability::GpuCapabilities;
use crate::model::handles::AdapterId;

/// A device opened on one adapter by `GpuSystem::open`.
pub struct GpuDevice {
    backend: Box<dyn DeviceBackend>,
    adapter: AdapterId,
    capabilities: GpuCapabilities,
}

impl GpuDevice {
    /// A device of `backend`, opened on `adapter`, with `capabilities` chosen at its opening.
    pub(crate) fn new(
        backend: Box<dyn DeviceBackend>,
        adapter: AdapterId,
        capabilities: GpuCapabilities,
    ) -> Self {
        Self {
            backend,
            adapter,
            capabilities,
        }
    }

    /// The adapter it was opened on.
    pub fn adapter(&self) -> AdapterId {
        self.adapter
    }

    /// Its capabilities: a value of this device, chosen once at its opening.
    pub fn capabilities(&self) -> &GpuCapabilities {
        &self.capabilities
    }

    /// The realization's device, cold, never on the path of an image: only the realization
    /// names its type, so only it can find it again by `downcast_ref`.
    pub fn realization(&self) -> &dyn Any {
        self.backend.as_any()
    }
}

impl core::fmt::Debug for GpuDevice {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GpuDevice")
            .field("adapter", &self.adapter)
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}
