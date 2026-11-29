//! The opening of a device of the reference backend.

use core::any::Any;

use crate::backend::{DeviceBackend, DeviceOptions, RuntimeConstraints};
use crate::model::error::GpuError;
use crate::model::handles::{AdapterAsked, AdapterId};
use crate::model::identity::GpuAdapterInfo;

/// A device of the reference backend: the adapter it simulates and the options it was opened
/// with. Each holds its own state; nothing is shared between two of them.
#[derive(Clone, Debug)]
pub struct ReferenceDevice {
    adapter: AdapterId,
    runtime: Option<RuntimeConstraints>,
}

impl ReferenceDevice {
    /// The adapter it simulates.
    pub fn adapter(&self) -> AdapterId {
        self.adapter
    }

    /// What a headset's runtime imposed at its opening.
    pub fn runtime(&self) -> Option<&RuntimeConstraints> {
        self.runtime.as_ref()
    }
}

impl DeviceBackend for ReferenceDevice {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Opens a device on `adapter`, one of `adapters`.
pub(super) fn open(
    adapters: &[GpuAdapterInfo],
    adapter: AdapterId,
    options: &DeviceOptions,
) -> Result<Box<dyn DeviceBackend>, GpuError> {
    if adapters.iter().all(|info| info.id != adapter) {
        return Err(GpuError::AdapterNotFound {
            asked: AdapterAsked::Id(adapter),
        });
    }
    Ok(Box::new(ReferenceDevice {
        adapter,
        runtime: options.runtime.clone(),
    }))
}
