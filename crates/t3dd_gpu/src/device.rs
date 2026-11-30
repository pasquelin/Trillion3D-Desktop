//! An open device: one per GPU opened, never a singleton. Two devices live side by side, each
//! with its own realization and its own capabilities.

use core::any::Any;

use crate::backend::DeviceBackend;
use crate::model::capability::GpuCapabilities;
use crate::model::handles::AdapterId;
use crate::model::identity::DriverIdentity;

/// A device opened on one adapter by `GpuSystem::open`. Its fields drop in the order they are
/// declared: the realization (`backend`) stays last, so that every part made on it is given
/// back first.
pub struct GpuDevice {
    adapter: AdapterId,
    identity: DriverIdentity,
    capabilities: GpuCapabilities,
    backend: Box<dyn DeviceBackend>,
}

impl GpuDevice {
    /// A device of `backend`, opened on `adapter` of `identity` (its generation the one
    /// spoken), with `capabilities` chosen at its opening.
    pub(crate) fn new(
        adapter: AdapterId,
        identity: DriverIdentity,
        capabilities: GpuCapabilities,
        backend: Box<dyn DeviceBackend>,
    ) -> Self {
        Self {
            adapter,
            identity,
            capabilities,
            backend,
        }
    }

    /// The identity of its driver, the generation spoken in `api`: the key of the pipeline
    /// cache.
    pub fn identity(&self) -> &DriverIdentity {
        &self.identity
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
            .field("identity", &self.identity)
            .field("capabilities", &self.capabilities)
            .finish_non_exhaustive()
    }
}
