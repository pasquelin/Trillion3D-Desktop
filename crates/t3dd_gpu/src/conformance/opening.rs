//! The opening of a device of a realization on the adapter `auto` chooses, which the tests of the
//! realizations and of the crates above them share, written once: the cases of the suite play on
//! such a device, and a machine without an adapter at the floor skips them, never fails them
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (b)).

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
