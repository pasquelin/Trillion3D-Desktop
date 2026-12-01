//! The service of the objects of the device of the module, at its service point (node S3 of
//! the main track): the objects destroyed given back once every queue passed them, the budget
//! read and the pressure classed, the fact `gpu.memory.budget_bytes` published again when the
//! budget the system gives changes, and what the trims of `gpu.memory.trim` deposited taken.
//! It runs only when the service of the module is asked — by a destruction, by a service point
//! that moved a request forward while some wait, by a trim of the command —, never per image
//! and never at rest.

use t3dd_journal::journal;
use t3dd_module::{FactOutbox, PrepareContext, ServiceContext};
use t3dd_settings::FactValue;
use t3dd_settings::fact_names::GPU_MEMORY_BUDGET_BYTES;

use crate::commands::status::GpuState;
use crate::device::GpuDevice;
use crate::memory::heap::TrimReport;
use crate::module::GPU_CHANNEL;

/// What the service point of the module does for the objects of its device. Made once, at the
/// preparation, with the device it serves.
pub(crate) struct ObjectService {
    /// The outbox of the facts of the module.
    facts: FactOutbox,
}

impl ObjectService {
    /// The service of the objects of `device`, opened by the preparation `context`: it keeps the
    /// outbox of the facts of the module, and gives `device` what asks the service of the
    /// module, before the device is shared.
    pub(crate) fn new(context: &PrepareContext<'_>, device: &mut GpuDevice) -> Self {
        device.set_service_requester(context.opener().service_requester());
        Self {
            facts: context.facts_out().clone(),
        }
    }

    /// Serves the objects of `device` once: the service point of the device, then the budget
    /// it read published again when it changed, then what the trims of the command deposited in
    /// the state of `ctx`, taken. A budget unchanged publishes nothing; a publication refused is
    /// said in the journal of the module.
    pub(crate) fn serve(&self, device: &GpuDevice, ctx: &mut ServiceContext<'_>) {
        let report = device.serve_objects();
        if let Some(budget) = report.budget.budget_bytes {
            let published = self
                .facts
                .publish(GPU_MEMORY_BUDGET_BYTES, FactValue::Unsigned(budget));
            if let Err(error) = published {
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "the fact gpu.memory.budget_bytes was not published: {}",
                    error.code
                );
            }
        }
        if let Ok(mut state) = ctx.world.resource_mut::<GpuState>() {
            state.asked.trims = TrimReport::default();
        }
    }
}
