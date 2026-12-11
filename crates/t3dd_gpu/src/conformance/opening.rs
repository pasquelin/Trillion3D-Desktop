//! The opening of a device of a realization on the adapter `auto` chooses, which the tests of the
//! realizations and of the crates above them share, written once: the cases of the suite play on
//! such a device, and a machine without an adapter at the floor skips them, never fails them
//! (`docs/design/gpu.md` amendment 22 line 2 (b)).

use std::sync::Arc;

use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig};
use t3dd_topology::CpuTopology;

use crate::{
    AdapterChoice, AdapterId, BackendOptions, DeviceOptions, GpuDevice, GpuError, GpuSystem,
    Realization,
};

/// The system of `realization`, its backend made with the options by default, and the adapter
/// `auto` chooses in it.
///
/// # Errors
///
/// `GpuError::NoUsableAdapter` on a machine without an adapter at the floor; any refusal of the
/// backend or of the system.
pub fn auto_adapter(realization: &Realization) -> Result<(GpuSystem, AdapterId), GpuError> {
    let system = (realization.make)(&BackendOptions::default())
        .and_then(|backend| GpuSystem::new(backend, None))?;
    let adapter = system.choose(AdapterChoice::Auto, false, None)?;
    Ok((system, adapter))
}

/// A device of `realization` on the adapter `auto` chooses, opened with `options`; `None` on a
/// machine without an adapter at the floor, and only then.
///
/// # Errors
///
/// Any other refusal of the backend, of the system or of the opening.
pub fn open_auto_device(
    realization: &Realization,
    options: &DeviceOptions,
) -> Result<Option<GpuDevice>, GpuError> {
    match auto_adapter(realization) {
        Ok((mut system, adapter)) => system.open(adapter, options).map(Some),
        Err(GpuError::NoUsableAdapter { .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

/// A scheduler started with `config` on the machine `topology`, on the threads of the system, and
/// the device `open` gives, its watcher started on that scheduler; `None` when `open` gives none
/// (no adapter at the floor). The scheduler comes first: on any early return the device, whose
/// watcher runs on it, goes before it, and a caller that keeps both lets the device go first.
///
/// # Errors
///
/// The refusal of the scheduler, of the opening or of the watcher, said.
pub fn watched_device(
    config: &SchedulerConfig,
    topology: &CpuTopology,
    open: &dyn Fn() -> Result<Option<GpuDevice>, GpuError>,
) -> Result<Option<(Scheduler, Arc<GpuDevice>)>, String> {
    let scheduler = Scheduler::start_with(config, topology, Box::new(NativeThreads))
        .map_err(|error| format!("a scheduler: {error}"))?;
    let Some(device) = open().map_err(|error| format!("a device: {error:?}"))? else {
        return Ok(None);
    };
    let device = Arc::new(device);
    device
        .start_watch_on(&scheduler)
        .map_err(|error| format!("the watcher: {error:?}"))?;
    Ok(Some((scheduler, device)))
}
